//! Bounded HTTP fetches for feeds and discovery pages (spec 002 FR-019,
//! FR-020, research R3 and R4).
//!
//! Redirects are followed here rather than by `reqwest`, so each request can
//! count its hops, refuse targets other than `http` and `https`, tell whether
//! every hop was permanent, and keep one deadline across the whole chain.

use std::collections::HashSet;
use std::io::Read;
use std::time::{Duration, Instant};

use reqwest::blocking::Client;
use reqwest::header::{
    ACCEPT, CONTENT_TYPE, ETAG, HeaderMap, HeaderValue, IF_MODIFIED_SINCE, IF_NONE_MATCH,
    LAST_MODIFIED, LOCATION, RETRY_AFTER,
};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc2822;
use url::Url;

/// What a request sends as `Accept`: feed types first, then HTML for
/// discovery.
const ACCEPT_FEEDS: &str = "application/rss+xml, application/atom+xml, application/feed+json, \
     application/json;q=0.9, application/xml;q=0.9, text/xml;q=0.9, text/html;q=0.8, */*;q=0.5";

/// Limits for every fetch. [`Default`] is the production policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchPolicy {
    /// Time allowed to connect.
    pub connect_timeout: Duration,
    /// Time allowed for a whole request, redirects and body included.
    pub request_timeout: Duration,
    /// Largest feed body accepted.
    pub max_feed_bytes: u64,
    /// Largest page body accepted for discovery.
    pub max_page_bytes: u64,
    /// Most redirects followed.
    pub max_redirects: usize,
    /// Requests at once during a refresh.
    pub max_concurrent: usize,
    /// Requests at once to the same host.
    pub max_per_host: usize,
}

impl Default for FetchPolicy {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(10),
            request_timeout: Duration::from_secs(30),
            max_feed_bytes: 10 * 1024 * 1024,
            max_page_bytes: 5 * 1024 * 1024,
            max_redirects: 5,
            max_concurrent: 6,
            max_per_host: 2,
        }
    }
}

/// Why a fetch failed (research R4). Messages name only the host and a status
/// code, never anything from the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FetchError {
    /// DNS failed, or the connection was refused or couldn't be made.
    Offline { host: String },
    /// The server didn't answer in time.
    TimedOut { host: String },
    /// The server answered with a status other than 2xx or 304.
    Http {
        host: String,
        status: u16,
        retry_after: Option<OffsetDateTime>,
    },
    /// The body was larger than the limit.
    TooLarge { limit: u64 },
    /// The body isn't a feed.
    NotAFeed,
    /// Too many redirects, or a redirect loop.
    TooManyRedirects { host: String },
    /// The address, or a redirect's target, isn't `http` or `https`.
    BadAddress,
}

impl FetchError {
    /// Plain words for the reader (data-model.md "Failure reasons").
    pub(crate) fn reason(&self) -> String {
        match self {
            Self::Offline { host } => format!("Couldn't connect to {host}."),
            Self::TimedOut { host } => format!("{host} took too long to answer."),
            Self::Http { host, status, .. } => match status {
                404 | 410 => format!("{host} says this feed no longer exists ({status})."),
                429 | 503 => format!("{host} asked kento to slow down; trying again later."),
                _ => format!("{host} answered with an error ({status})."),
            },
            Self::TooLarge { limit } => {
                format!("The feed is larger than kento accepts ({}).", size(*limit))
            }
            Self::NotAFeed => "This address isn't a feed any more.".to_owned(),
            Self::TooManyRedirects { host } => format!("{host} redirects too many times."),
            Self::BadAddress => "The feed address isn't a web address kento can fetch.".to_owned(),
        }
    }

    /// When the server asked to be tried again, if it did.
    pub(crate) const fn retry_after(&self) -> Option<OffsetDateTime> {
        match self {
            Self::Http { retry_after, .. } => *retry_after,
            _ => None,
        }
    }

    pub(crate) const fn is_offline(&self) -> bool {
        matches!(self, Self::Offline { .. })
    }
}

/// `10 MB`, or `256 KB` for limits under a megabyte.
fn size(bytes: u64) -> String {
    const MB: u64 = 1024 * 1024;
    if bytes >= MB {
        format!("{} MB", bytes / MB)
    } else {
        format!("{} KB", bytes / 1024)
    }
}

/// Validators from the last fetch, sent for a conditional GET.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Validators<'a> {
    pub etag: Option<&'a str>,
    pub last_modified: Option<&'a str>,
}

/// A completed fetch.
#[derive(Debug, Clone)]
pub(crate) struct Fetched {
    /// The address that answered, after redirects.
    pub url: Url,
    /// `true` when there was at least one redirect and every one was
    /// permanent (301 or 308).
    pub moved_permanently: bool,
    /// The server answered 304 Not Modified; `body` is empty.
    pub not_modified: bool,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
}

impl Fetched {
    /// Whether the response is an HTML page (for discovery).
    pub(crate) fn is_html(&self) -> bool {
        if self
            .content_type
            .as_deref()
            .is_some_and(|t| t.to_ascii_lowercase().contains("html"))
        {
            return true;
        }
        let start: Vec<u8> = self
            .body
            .iter()
            .skip_while(|b| b.is_ascii_whitespace())
            .take(15)
            .map(u8::to_ascii_lowercase)
            .collect();
        start.starts_with(b"<!doctype html") || start.starts_with(b"<html")
    }
}

/// An HTTP client that follows the [`FetchPolicy`]: no cookies, no
/// `Referer`, a kento `User-Agent`, and bounded time, size, and redirects.
pub(crate) struct Fetcher {
    client: Client,
    policy: FetchPolicy,
}

impl Fetcher {
    pub(crate) fn new(policy: FetchPolicy) -> Result<Self, reqwest::Error> {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static(ACCEPT_FEEDS));
        let client = Client::builder()
            .user_agent(concat!(
                "kento/",
                env!("CARGO_PKG_VERSION"),
                " (+https://github.com/kafkade/kento)"
            ))
            .default_headers(headers)
            .redirect(reqwest::redirect::Policy::none())
            .referer(false)
            .connect_timeout(policy.connect_timeout)
            .timeout(policy.request_timeout)
            .build()?;
        Ok(Self { client, policy })
    }

    pub(crate) const fn policy(&self) -> &FetchPolicy {
        &self.policy
    }

    /// GET `url`, following redirects, with at most `max_bytes` of body.
    pub(crate) fn get(
        &self,
        url: &Url,
        validators: Validators<'_>,
        max_bytes: u64,
    ) -> Result<Fetched, FetchError> {
        let deadline = Instant::now() + self.policy.request_timeout;
        let mut current = url.clone();
        let mut seen: HashSet<Url> = HashSet::from([current.clone()]);
        let mut hops = 0usize;
        let mut permanent = true;
        loop {
            if !is_web(&current) {
                return Err(FetchError::BadAddress);
            }
            let host = host_of(&current);
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(FetchError::TimedOut { host });
            }
            let mut request = self.client.get(current.as_str()).timeout(remaining);
            if let Some(etag) = validators.etag {
                request = request.header(IF_NONE_MATCH, etag);
            }
            if let Some(date) = validators.last_modified {
                request = request.header(IF_MODIFIED_SINCE, date);
            }
            let response = request.send().map_err(|e| transport_error(&e, &host))?;
            let status = response.status();

            if status.is_redirection() && status.as_u16() != 304 {
                let next = response
                    .headers()
                    .get(LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|loc| current.join(loc.trim()).ok());
                let Some(next) = next else {
                    return Err(FetchError::Http {
                        host,
                        status: status.as_u16(),
                        retry_after: None,
                    });
                };
                if !is_web(&next) {
                    return Err(FetchError::BadAddress);
                }
                hops += 1;
                if hops > self.policy.max_redirects || !seen.insert(next.clone()) {
                    return Err(FetchError::TooManyRedirects { host });
                }
                permanent &= matches!(status.as_u16(), 301 | 308);
                current = next;
                continue;
            }

            let header = |name| {
                response
                    .headers()
                    .get(name)
                    .and_then(|v: &HeaderValue| v.to_str().ok())
                    .map(str::to_owned)
            };
            if status.as_u16() == 304 {
                return Ok(Fetched {
                    url: current,
                    moved_permanently: hops > 0 && permanent,
                    not_modified: true,
                    etag: header(ETAG),
                    last_modified: header(LAST_MODIFIED),
                    content_type: None,
                    body: Vec::new(),
                });
            }
            if !status.is_success() {
                let retry_after = matches!(status.as_u16(), 429 | 503)
                    .then(|| header(RETRY_AFTER))
                    .flatten()
                    .and_then(|v| parse_retry_after(&v, OffsetDateTime::now_utc()));
                return Err(FetchError::Http {
                    host,
                    status: status.as_u16(),
                    retry_after,
                });
            }
            if response.content_length().is_some_and(|n| n > max_bytes) {
                return Err(FetchError::TooLarge { limit: max_bytes });
            }
            let etag = header(ETAG);
            let last_modified = header(LAST_MODIFIED);
            let content_type = header(CONTENT_TYPE);
            let body = read_limited(response, max_bytes, &host)?;
            return Ok(Fetched {
                url: current,
                moved_permanently: hops > 0 && permanent,
                not_modified: false,
                etag,
                last_modified,
                content_type,
                body,
            });
        }
    }
}

/// Read at most `max_bytes`; one byte more fails as too large.
fn read_limited(
    response: reqwest::blocking::Response,
    max_bytes: u64,
    host: &str,
) -> Result<Vec<u8>, FetchError> {
    let mut body = Vec::new();
    response
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut body)
        .map_err(|e| {
            let timed_out = e.kind() == std::io::ErrorKind::TimedOut
                || e.get_ref()
                    .and_then(|inner| inner.downcast_ref::<reqwest::Error>())
                    .is_some_and(reqwest::Error::is_timeout);
            if timed_out {
                FetchError::TimedOut {
                    host: host.to_owned(),
                }
            } else {
                FetchError::Offline {
                    host: host.to_owned(),
                }
            }
        })?;
    if u64::try_from(body.len()).unwrap_or(u64::MAX) > max_bytes {
        return Err(FetchError::TooLarge { limit: max_bytes });
    }
    Ok(body)
}

fn transport_error(err: &reqwest::Error, host: &str) -> FetchError {
    // A connection that was never made is offline, even when it timed out
    // (a dead network, or Windows retrying a refused port); only a server
    // that accepted and then stalled took too long.
    if err.is_timeout() && !err.is_connect() {
        FetchError::TimedOut {
            host: host.to_owned(),
        }
    } else {
        FetchError::Offline {
            host: host.to_owned(),
        }
    }
}

fn is_web(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https") && url.host_str().is_some_and(|h| !h.is_empty())
}

pub(crate) fn host_of(url: &Url) -> String {
    url.host_str().unwrap_or("the server").to_owned()
}

/// Normalise what the reader typed: trim it, and add `https://` when it has
/// no scheme. `None` unless the result is an `http` or `https` address.
pub(crate) fn normalize_address(input: &str) -> Option<Url> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_owned()
    } else if trimmed.contains(':') && !looks_like_host_port(trimmed) {
        // `mailto:`, `javascript:`, and other schemes without `//`.
        return None;
    } else {
        format!("https://{trimmed}")
    };
    Url::parse(&with_scheme).ok().filter(is_web)
}

/// `host:port/path`, which has a colon but no scheme.
fn looks_like_host_port(s: &str) -> bool {
    s.split_once(':').is_some_and(|(_, rest)| {
        rest.split(['/', '?', '#'])
            .next()
            .is_some_and(|port| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// A `Retry-After` value: seconds, or an HTTP date.
pub(crate) fn parse_retry_after(value: &str, now: OffsetDateTime) -> Option<OffsetDateTime> {
    let value = value.trim();
    if let Ok(seconds) = value.parse::<u32>() {
        return Some(now + time::Duration::seconds(i64::from(seconds)));
    }
    OffsetDateTime::parse(value, &Rfc2822).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    #[test]
    fn retry_after_seconds_and_http_date() {
        let now = datetime!(2027-01-01 12:00 UTC);
        assert_eq!(
            parse_retry_after(" 120 ", now),
            Some(now + time::Duration::minutes(2))
        );
        assert_eq!(
            parse_retry_after("Fri, 01 Jan 2027 13:00:00 GMT", now),
            Some(datetime!(2027-01-01 13:00 UTC))
        );
        assert_eq!(parse_retry_after("soon", now), None);
        assert_eq!(parse_retry_after("-5", now), None);
    }

    #[test]
    fn addresses_get_https_and_other_schemes_are_refused() {
        let url = |s| normalize_address(s).map(|u| u.to_string());
        assert_eq!(
            url(" example.com/feed "),
            Some("https://example.com/feed".to_owned())
        );
        assert_eq!(
            url("localhost:8080/feed"),
            Some("https://localhost:8080/feed".to_owned())
        );
        assert_eq!(
            url("http://example.com"),
            Some("http://example.com/".to_owned())
        );
        for bad in [
            "",
            "ftp://x.example/",
            "mailto:a@b.c",
            "javascript:alert(1)",
            "http://",
        ] {
            assert_eq!(url(bad), None, "{bad}");
        }
    }

    #[test]
    fn reasons_name_only_host_and_status() {
        let host = "example.com".to_owned();
        let http = |status| FetchError::Http {
            host: host.clone(),
            status,
            retry_after: None,
        };
        assert_eq!(
            http(404).reason(),
            "example.com says this feed no longer exists (404)."
        );
        assert_eq!(
            http(429).reason(),
            "example.com asked kento to slow down; trying again later."
        );
        assert_eq!(
            http(502).reason(),
            "example.com answered with an error (502)."
        );
        assert_eq!(
            FetchError::TooLarge {
                limit: FetchPolicy::default().max_feed_bytes
            }
            .reason(),
            "The feed is larger than kento accepts (10 MB)."
        );
    }
}
