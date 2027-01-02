//! Feed discovery: the feeds a web page advertises in its `<link>` elements
//! (spec 002 FR-002, research R9).

use scraper::{Html, Selector};
use url::Url;

/// A feed a page advertises.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedCandidate {
    /// The feed's absolute address.
    pub url: String,
    /// The link's `title` attribute, if any.
    pub title: Option<String>,
}

/// The `type` values that mark a `<link rel="alternate">` as a feed.
const FEED_TYPES: &[&str] = &[
    "application/rss+xml",
    "application/atom+xml",
    "application/feed+json",
    "application/json",
    "application/xml",
];

/// The feeds the HTML page `html`, fetched from `base_url`, advertises, in
/// document order and without duplicates.
///
/// A candidate is a `<link>` whose `rel` includes `alternate` and whose `type`
/// is a feed type. Its `href` is resolved against the page's `<base href>`, if
/// any, otherwise against `base_url`; only `http` and `https` addresses are
/// kept.
#[must_use]
pub fn discover(html: &[u8], base_url: &str) -> Vec<FeedCandidate> {
    let doc = Html::parse_document(&String::from_utf8_lossy(html));
    let Ok(page) = Url::parse(base_url) else {
        return Vec::new();
    };
    let base = Selector::parse("base[href]")
        .ok()
        .and_then(|sel| doc.select(&sel).next())
        .and_then(|el| el.value().attr("href"))
        .and_then(|href| page.join(href.trim()).ok())
        .unwrap_or(page);
    let Ok(links) = Selector::parse("link[rel][href]") else {
        return Vec::new();
    };

    let mut found: Vec<FeedCandidate> = Vec::new();
    for link in doc.select(&links) {
        let el = link.value();
        let rel = el.attr("rel").unwrap_or_default();
        if !rel
            .split_ascii_whitespace()
            .any(|r| r.eq_ignore_ascii_case("alternate"))
        {
            continue;
        }
        let kind = el
            .attr("type")
            .unwrap_or_default()
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if !FEED_TYPES.contains(&kind.as_str()) {
            continue;
        }
        let Some(url) = el
            .attr("href")
            .and_then(|href| base.join(href.trim()).ok())
            .filter(|u| matches!(u.scheme(), "http" | "https"))
        else {
            continue;
        };
        let url = url.to_string();
        if found.iter().any(|c| c.url == url) {
            continue;
        }
        let title = el
            .attr("title")
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_owned);
        found.push(FeedCandidate { url, title });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(head: &str) -> Vec<u8> {
        format!("<!doctype html><html><head>{head}</head><body>hi</body></html>").into_bytes()
    }

    fn urls(found: &[FeedCandidate]) -> Vec<&str> {
        found.iter().map(|c| c.url.as_str()).collect()
    }

    #[test]
    fn no_feeds() {
        let html = page(r#"<link rel="stylesheet" href="/a.css"><title>x</title>"#);
        assert!(discover(&html, "https://site.example/").is_empty());
    }

    #[test]
    fn one_feed_with_title() {
        let html = page(
            r#"<link rel="alternate" type="application/rss+xml" title="Posts" href="https://site.example/feed.xml">"#,
        );
        assert_eq!(
            discover(&html, "https://site.example/"),
            [FeedCandidate {
                url: "https://site.example/feed.xml".to_owned(),
                title: Some("Posts".to_owned()),
            }]
        );
    }

    #[test]
    fn several_feeds_in_document_order() {
        let html = page(
            r#"<link rel="alternate" type="application/atom+xml" href="/atom.xml">
               <link rel="alternate" type="application/rss+xml" href="/rss.xml">
               <link rel="alternate" type="application/feed+json" href="/feed.json">"#,
        );
        assert_eq!(
            urls(&discover(&html, "https://site.example/blog/")),
            [
                "https://site.example/atom.xml",
                "https://site.example/rss.xml",
                "https://site.example/feed.json",
            ]
        );
    }

    #[test]
    fn relative_hrefs_resolve_against_the_page() {
        let html = page(r#"<link rel="alternate" type="application/rss+xml" href="feed.xml">"#);
        assert_eq!(
            urls(&discover(&html, "https://site.example/blog/post")),
            ["https://site.example/blog/feed.xml"]
        );
    }

    #[test]
    fn base_href_wins_over_the_page_address() {
        let html = page(
            r#"<base href="https://cdn.example/root/">
               <link rel="alternate" type="application/rss+xml" href="feed.xml">"#,
        );
        assert_eq!(
            urls(&discover(&html, "https://site.example/blog/")),
            ["https://cdn.example/root/feed.xml"]
        );
    }

    #[test]
    fn each_accepted_type() {
        for ty in FEED_TYPES {
            let html = page(&format!(
                r#"<link rel="alternate" type="{ty}; charset=utf-8" href="/f">"#
            ));
            assert_eq!(
                urls(&discover(&html, "https://site.example/")),
                ["https://site.example/f"],
                "{ty}"
            );
        }
        let html = page(r#"<link rel="alternate" type="text/html" href="/fr">"#);
        assert!(discover(&html, "https://site.example/").is_empty());
        let html = page(r#"<link rel="icon" type="application/rss+xml" href="/x">"#);
        assert!(discover(&html, "https://site.example/").is_empty());
    }

    #[test]
    fn rel_and_type_are_case_insensitive_and_rel_may_have_several_values() {
        let html = page(r#"<link rel="Alternate Home" type="Application/RSS+XML" href="/f">"#);
        assert_eq!(
            urls(&discover(&html, "https://site.example/")),
            ["https://site.example/f"]
        );
    }

    #[test]
    fn duplicates_removed() {
        let html = page(
            r#"<link rel="alternate" type="application/rss+xml" href="/feed.xml">
               <link rel="alternate" type="application/rss+xml" href="https://site.example/feed.xml">"#,
        );
        assert_eq!(discover(&html, "https://site.example/").len(), 1);
    }

    #[test]
    fn non_http_addresses_dropped() {
        let html = page(
            r#"<link rel="alternate" type="application/rss+xml" href="ftp://site.example/f.xml">
               <link rel="alternate" type="application/rss+xml" href="javascript:alert(1)">
               <link rel="alternate" type="application/rss+xml" href="http://site.example/ok.xml">"#,
        );
        assert_eq!(
            urls(&discover(&html, "https://site.example/")),
            ["http://site.example/ok.xml"]
        );
    }
}
