//! Contract tests for the feed calls in the `UniFFI` facade (spec 002,
//! contracts/ffi-feeds.md), against the in-process fixture server with a short
//! fetch policy (feature `test-support`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
mod support;

use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use common::{TempDir, path_string};
use kento_uniffi::{
    FeedHealth, FeedRefreshReport, FeedSubscription, FetchPolicy, KentoError, Library,
    RefreshTrigger, ShareCapture, ShareContentKind, SubscribeError, SubscribeOutcome,
};
use support::fixture_server::{
    FixtureServer, Gate, Request, Response, refused_url, unroutable_url,
};
use support::fixtures::{
    ATOM, BASE_HREF, JSON_FEED, NO_GUID, NOT_A_FEED, RSS_30, SITE_NONE, SITE_ONE, SITE_SEVERAL,
    UNDATED,
};

const HOST: &str = "127.0.0.1";

fn test_policy() -> FetchPolicy {
    FetchPolicy {
        connect_timeout: Duration::from_millis(300),
        request_timeout: Duration::from_millis(700),
        max_feed_bytes: 256 * 1024,
        max_page_bytes: 128 * 1024,
        ..FetchPolicy::default()
    }
}

/// An empty on-disk library with the short test policy.
struct Lib {
    dir: TempDir,
    lib: Arc<Library>,
}

impl std::ops::Deref for Lib {
    type Target = Library;
    fn deref(&self) -> &Library {
        &self.lib
    }
}

impl Lib {
    fn db_path(&self) -> PathBuf {
        self.dir.db()
    }

    /// The stored feed row, read through a second connection.
    fn stored_feed(&self, id: &str) -> kento_core::model::Feed {
        let db = kento_storage::Database::open(&self.db_path()).unwrap();
        db.get_feed(id.parse().unwrap()).unwrap()
    }
}

fn library() -> Lib {
    let dir = TempDir::new("feeds");
    let lib = Library::open(path_string(&dir.db())).unwrap();
    lib.set_fetch_policy_for_tests(test_policy());
    Lib { dir, lib }
}

/// A library for tests that hold a response with a [`Gate`]: the request time
/// limit is long, so the gate, not the clock, decides when a fetch ends.
fn gated_library() -> Lib {
    let lib = library();
    lib.set_fetch_policy_for_tests(FetchPolicy {
        request_timeout: Duration::from_secs(30),
        ..test_policy()
    });
    lib
}

fn subscribed(outcome: Result<SubscribeOutcome, SubscribeError>) -> (FeedSubscription, u32) {
    match outcome {
        Ok(SubscribeOutcome::Subscribed { feed, new_items }) => (feed, new_items),
        other => panic!("expected Subscribed, got {other:?}"),
    }
}

fn feed_by_id(lib: &Library, id: &str) -> FeedSubscription {
    lib.feeds().into_iter().find(|f| f.id == id).unwrap()
}

fn titles_in_feed(lib: &Library, id: &str) -> Vec<String> {
    lib.items_in_feed(id.to_owned())
        .unwrap()
        .into_iter()
        .map(|i| i.title)
        .collect()
}

/// An Atom feed titled "Generated" with entries `(id, link)`, newest first.
fn atom_with(entries: &[(&str, &str)]) -> Vec<u8> {
    use std::fmt::Write as _;
    let mut body = String::new();
    for (i, (id, link)) in entries.iter().enumerate() {
        let minute = 59 - (i % 60);
        let hour = 23 - (i / 60) % 24;
        let _ = write!(
            body,
            "<entry><title>{id}</title><link href=\"{link}\"/><id>{id}</id>\
             <updated>2026-12-28T{hour:02}:{minute:02}:00Z</updated></entry>"
        );
    }
    format!(
        "<?xml version=\"1.0\"?><feed xmlns=\"http://www.w3.org/2005/Atom\">\
         <title>Generated</title><id>urn:gen</id>{body}</feed>"
    )
    .into_bytes()
}

fn refresh(lib: &Library, trigger: RefreshTrigger) -> FeedRefreshReport {
    lib.refresh_feeds(trigger)
}

fn one(id: &str) -> RefreshTrigger {
    RefreshTrigger::OneFeed {
        feed_id: id.to_owned(),
    }
}

fn spawn_refresh(lib: &Lib) -> thread::JoinHandle<FeedRefreshReport> {
    let lib = Arc::clone(&lib.lib);
    thread::spawn(move || lib.refresh_feeds(RefreshTrigger::AllFeeds))
}

// ---------------------------------------------------------------------------
// User story 1: subscribe by feed address (T012)
// ---------------------------------------------------------------------------

#[test]
fn subscribe_feed_address_rss() {
    let server = FixtureServer::start();
    server.set("/rss.xml", Response::rss(RSS_30));
    let lib = library();

    let (feed, new_items) = subscribed(lib.subscribe(server.url("/rss.xml")));
    assert_eq!(feed.title, "Fixture RSS");
    assert_eq!(feed.url, server.url("/rss.xml"));
    assert_eq!(feed.health, FeedHealth::Ok);
    assert!(feed.last_success_at_millis.is_some());
    assert_eq!(new_items, 20);

    let inbox = lib.inbox();
    assert_eq!(inbox.len(), 20);
    assert!(
        inbox
            .iter()
            .all(|i| i.source_name.as_deref() == Some("Fixture RSS"))
    );
    let post = inbox.iter().find(|i| i.title == "Post 30").unwrap();
    assert_eq!(
        post.url.as_deref(),
        Some("https://rss.example.com/posts/30")
    );
    assert_eq!(post.excerpt.as_deref(), Some("Summary of post 30."));
    assert_eq!(lib.feeds().len(), 1);
}

#[test]
fn subscribe_feed_address_atom() {
    let server = FixtureServer::start();
    server.set("/atom.xml", Response::atom(ATOM));
    let lib = library();

    let (feed, new_items) = subscribed(lib.subscribe(server.url("/atom.xml")));
    assert_eq!(feed.title, "Fixture Atom");
    assert_eq!(new_items, 3);
    let item = lib
        .inbox()
        .into_iter()
        .find(|i| i.title == "Atom three")
        .unwrap();
    assert_eq!(item.content_text.as_deref(), Some("Third & last."));
    assert_eq!(item.source_name.as_deref(), Some("Fixture Atom"));
}

#[test]
fn subscribe_feed_address_json() {
    let server = FixtureServer::start();
    server.set("/feed.json", Response::json(JSON_FEED));
    let lib = library();

    let (feed, new_items) = subscribed(lib.subscribe(server.url("/feed.json")));
    assert_eq!(feed.title, "Fixture JSON Feed");
    assert_eq!(new_items, 2);
    assert_eq!(titles_in_feed(&lib, &feed.id), ["JSON two", "JSON one"]);
}

#[test]
fn subscribe_without_guids_keys_on_links_and_drops_entries_with_neither() {
    let server = FixtureServer::start();
    server.set("/no-guid.xml", Response::rss(NO_GUID));
    let lib = library();

    let (feed, new_items) = subscribed(lib.subscribe(server.url("/no-guid.xml")));
    assert_eq!(new_items, 2);
    let urls: Vec<String> = lib
        .items_in_feed(feed.id.clone())
        .unwrap()
        .into_iter()
        .filter_map(|i| i.url)
        .collect();
    assert!(urls.contains(&"https://noguid.example.com/one".to_owned()));
    let report = refresh(&lib, one(&feed.id));
    assert_eq!(report.new_items, 0, "{report:?}");
}

#[test]
fn subscribe_same_address_is_refused() {
    let server = FixtureServer::start();
    server.set("/atom.xml", Response::atom(ATOM));
    let lib = library();
    let (feed, _) = subscribed(lib.subscribe(server.url("/atom.xml")));

    let again = lib.subscribe(format!("  {}  ", server.url("/atom.xml")));
    match again {
        Err(SubscribeError::AlreadySubscribed { feed_id, title }) => {
            assert_eq!(feed_id, feed.id);
            assert_eq!(title, "Fixture Atom");
        }
        other => panic!("expected AlreadySubscribed, got {other:?}"),
    }
    assert_eq!(
        server.requests_for("/atom.xml").len(),
        1,
        "no network the second time"
    );
}

#[test]
fn subscribe_redirect_to_existing_is_refused() {
    let server = FixtureServer::start();
    server.set("/atom.xml", Response::atom(ATOM));
    server.set("/old", Response::redirect(301, "/atom.xml"));
    let lib = library();
    subscribed(lib.subscribe(server.url("/atom.xml")));

    assert!(matches!(
        lib.subscribe(server.url("/old")),
        Err(SubscribeError::AlreadySubscribed { .. })
    ));
    assert_eq!(lib.feeds().len(), 1);
}

#[test]
fn first_fetch_keeps_newest_20() {
    let server = FixtureServer::start();
    server.set("/rss.xml", Response::rss(RSS_30));
    server.set("/undated.xml", Response::rss(UNDATED));
    let lib = library();

    let (rss, _) = subscribed(lib.subscribe(server.url("/rss.xml")));
    let expected: Vec<String> = (11..=30).rev().map(|n| format!("Post {n}")).collect();
    assert_eq!(titles_in_feed(&lib, &rss.id), expected);

    let (undated, new_items) = subscribed(lib.subscribe(server.url("/undated.xml")));
    assert_eq!(new_items, 20);
    let mut titles = titles_in_feed(&lib, &undated.id);
    titles.sort();
    let mut expected: Vec<String> = (1..=20).map(|n| format!("Undated {n}")).collect();
    expected.sort();
    assert_eq!(titles, expected, "the first 20 in document order");
}

#[test]
fn subscribe_errors_offline() {
    let lib = library();
    assert!(matches!(
        lib.subscribe(refused_url("/feed.xml")),
        Err(SubscribeError::Offline)
    ));
    assert!(lib.feeds().is_empty());
}

/// A connection that can't be made before the connect time limit (a dead
/// network, or Windows retrying a refused port) is offline, not a slow server.
#[test]
fn connect_timeout_counts_as_offline() {
    let lib = library();
    assert!(matches!(
        lib.subscribe(unroutable_url("/feed.xml")),
        Err(SubscribeError::Offline)
    ));
}

#[test]
fn subscribe_errors_http() {
    let server = FixtureServer::start();
    let lib = library();
    match lib.subscribe(server.url("/missing.xml")) {
        Err(SubscribeError::HttpStatus { status, message }) => {
            assert_eq!(status, 404);
            assert_eq!(
                message,
                format!("{HOST} says this feed no longer exists (404).")
            );
        }
        other => panic!("expected HttpStatus, got {other:?}"),
    }
}

#[test]
fn subscribe_errors_not_a_feed() {
    let server = FixtureServer::start();
    server.set("/notes.txt", Response::ok("text/plain", NOT_A_FEED));
    let lib = library();
    assert!(matches!(
        lib.subscribe(server.url("/notes.txt")),
        Err(SubscribeError::NotAFeed { .. })
    ));
}

#[test]
fn subscribe_errors_too_large() {
    let server = FixtureServer::start();
    server.set("/big.xml", Response::rss(vec![b' '; 300 * 1024]));
    let lib = library();
    assert!(matches!(
        lib.subscribe(server.url("/big.xml")),
        Err(SubscribeError::TooLarge { .. })
    ));
}

#[test]
fn subscribe_errors_invalid_address() {
    let lib = library();
    for address in ["", "   ", "http://", "https://exa mple.com/feed"] {
        assert!(
            matches!(
                lib.subscribe(address.to_owned()),
                Err(SubscribeError::InvalidAddress { .. })
            ),
            "{address:?}"
        );
    }
}

#[test]
fn subscribe_adds_https_when_no_scheme() {
    let server = FixtureServer::start();
    let lib = library();
    // The fixture server speaks plain HTTP, so an `https://` request to it
    // fails to connect: proof that `https://` was added.
    let address = server.url("/atom.xml").replace("http://", "");
    let result = lib.subscribe(address);
    assert!(matches!(result, Err(SubscribeError::Offline)), "{result:?}");
}

#[test]
fn refuses_non_http_schemes() {
    let server = FixtureServer::start();
    server.set("/to-file", Response::redirect(302, "file:///etc/passwd"));
    let lib = library();
    for address in [
        "ftp://example.com/feed.xml",
        "file:///etc/passwd",
        "javascript:alert(1)",
    ] {
        assert!(
            matches!(
                lib.subscribe(address.to_owned()),
                Err(SubscribeError::InvalidAddress { .. })
            ),
            "{address}"
        );
    }
    assert!(matches!(
        lib.subscribe(server.url("/to-file")),
        Err(SubscribeError::InvalidAddress { .. })
    ));
}

#[test]
fn sends_no_cookies_or_referer() {
    let server = FixtureServer::start();
    server.set(
        "/start",
        Response::redirect(302, "/atom.xml").header("Set-Cookie", "session=secret; Path=/"),
    );
    server.set(
        "/atom.xml",
        Response::atom(ATOM).header("Set-Cookie", "b=2"),
    );
    let lib = library();
    subscribed(lib.subscribe(server.url("/start")));
    let id = lib.feeds()[0].id.clone();
    refresh(&lib, one(&id));

    let requests = server.requests();
    assert!(requests.len() >= 3);
    for r in &requests {
        assert_eq!(r.method, "GET");
        assert!(r.header("Cookie").is_none(), "{r:?}");
        assert!(r.header("Referer").is_none(), "{r:?}");
        assert!(
            r.header("User-Agent").unwrap().starts_with("kento/"),
            "{r:?}"
        );
        assert!(
            r.header("Accept")
                .unwrap()
                .starts_with("application/rss+xml")
        );
    }
}

#[test]
fn timeout() {
    let server = FixtureServer::start();
    server.set(
        "/slow.xml",
        Response::atom(ATOM).delay(Duration::from_secs(3)),
    );
    server.set(
        "/dribble.xml",
        Response::atom(ATOM).slow_body(16, Duration::from_millis(100)),
    );
    let lib = library();
    for path in ["/slow.xml", "/dribble.xml"] {
        let started = Instant::now();
        let result = lib.subscribe(server.url(path));
        assert!(started.elapsed() < Duration::from_secs(2), "{path}");
        match result {
            Err(SubscribeError::Unreachable { message }) => {
                assert_eq!(message, format!("{HOST} took too long to answer."));
            }
            other => panic!("{path}: expected Unreachable, got {other:?}"),
        }
    }
}

#[test]
fn too_large() {
    let server = FixtureServer::start();
    server.set("/atom.xml", Response::atom(ATOM));
    let lib = library();
    let (feed, _) = subscribed(lib.subscribe(server.url("/atom.xml")));

    let mut big = ATOM.to_vec();
    big.extend(vec![b' '; 300 * 1024]);
    server.set("/atom.xml", Response::atom(big));
    let report = refresh(&lib, one(&feed.id));
    assert_eq!(report.failures.len(), 1);
    assert!(
        report.failures[0]
            .reason
            .starts_with("The feed is larger than kento accepts"),
        "{report:?}"
    );
}

#[test]
fn too_many_redirects() {
    let server = FixtureServer::start();
    server.set("/atom.xml", Response::atom(ATOM));
    // r5 → r4 → … → r1 → the feed: five hops, allowed; r6 is one too many.
    for n in 1..=6 {
        let next = if n == 1 {
            "/atom.xml".to_owned()
        } else {
            format!("/r{}", n - 1)
        };
        server.set(&format!("/r{n}"), Response::redirect(302, &next));
    }
    let lib = library();
    subscribed(lib.subscribe(server.url("/r5")));

    let lib = library();
    match lib.subscribe(server.url("/r6")) {
        Err(SubscribeError::Unreachable { message }) => {
            assert_eq!(message, format!("{HOST} redirects too many times."));
        }
        other => panic!("expected Unreachable, got {other:?}"),
    }
}

#[test]
fn redirect_loop() {
    let server = FixtureServer::start();
    server.set("/a", Response::redirect(302, "/b"));
    server.set("/b", Response::redirect(302, "/a"));
    let lib = library();
    assert!(matches!(
        lib.subscribe(server.url("/a")),
        Err(SubscribeError::Unreachable { .. })
    ));
    assert!(server.requests().len() <= 6);
}

#[test]
fn resubscribe_revives_row() {
    let server = FixtureServer::start();
    server.set("/rss.xml", Response::rss(RSS_30).header("ETag", "\"v1\""));
    let lib = library();
    let (feed, _) = subscribed(lib.subscribe(server.url("/rss.xml")));
    lib.unsubscribe(feed.id.clone()).unwrap();
    assert!(lib.feeds().is_empty());

    let (again, new_items) = subscribed(lib.subscribe(server.url("/rss.xml")));
    assert_eq!(again.id, feed.id, "the same row is revived");
    assert_eq!(new_items, 20);
    assert_eq!(lib.feeds().len(), 1);
}

// ---------------------------------------------------------------------------
// User story 2: refresh (T022)
// ---------------------------------------------------------------------------

#[test]
fn conditional_get_sends_validators_and_handles_304() {
    let server = FixtureServer::start();
    server.set_fn("/atom.xml", |r: &Request| {
        if r.header("If-None-Match") == Some("\"v1\"") {
            Response::status(304)
        } else {
            Response::atom(ATOM)
                .header("ETag", "\"v1\"")
                .header("Last-Modified", "Tue, 01 Dec 2026 10:00:00 GMT")
        }
    });
    let lib = library();
    let (feed, _) = subscribed(lib.subscribe(server.url("/atom.xml")));

    let report = refresh(&lib, RefreshTrigger::AllFeeds);
    assert_eq!(report.feeds_checked, 1);
    assert_eq!(report.feeds_not_modified, 1);
    assert_eq!(report.new_items, 0);
    assert!(report.failures.is_empty());
    let last = server.requests_for("/atom.xml").pop().unwrap();
    assert_eq!(last.header("If-None-Match"), Some("\"v1\""));
    assert_eq!(
        last.header("If-Modified-Since"),
        Some("Tue, 01 Dec 2026 10:00:00 GMT")
    );
    assert_eq!(feed_by_id(&lib, &feed.id).health, FeedHealth::Ok);
}

#[test]
fn no_duplicate_on_refresh() {
    let server = FixtureServer::start();
    let a = ("a", "https://dup.example/a");
    let b = ("b", "https://dup.example/b");
    server.set("/feed", Response::atom(atom_with(&[a])));
    let lib = library();
    let (feed, _) = subscribed(lib.subscribe(server.url("/feed")));

    server.set("/feed", Response::atom(atom_with(&[b, a])));
    assert_eq!(refresh(&lib, RefreshTrigger::AllFeeds).new_items, 1);
    assert_eq!(refresh(&lib, RefreshTrigger::AllFeeds).new_items, 0);
    let mut titles = titles_in_feed(&lib, &feed.id);
    titles.sort();
    assert_eq!(titles, ["a", "b"]);
    assert_eq!(lib.inbox().len(), 2);
}

#[test]
fn link_already_in_library_is_skipped() {
    let lib = library();
    lib.ingest_share_capture(ShareCapture {
        capture_id: uuid::Uuid::new_v4().to_string(),
        captured_at_millis: 0,
        content_kind: ShareContentKind::Url,
        url: Some("https://atom.example.com/2?utm_source=x".to_owned()),
        selected_text: None,
        page_title: Some("Saved".to_owned()),
        source_app: None,
    })
    .unwrap();
    let server = FixtureServer::start();
    server.set("/atom.xml", Response::atom(ATOM));

    let (feed, new_items) = subscribed(lib.subscribe(server.url("/atom.xml")));
    assert_eq!(new_items, 2);
    assert_eq!(feed.health, FeedHealth::Ok);
    assert_eq!(lib.inbox().len(), 3);
}

#[test]
fn skipped_entries_never_added_later() {
    let server = FixtureServer::start();
    server.set("/rss.xml", Response::rss(RSS_30));
    let lib = library();
    let (feed, _) = subscribed(lib.subscribe(server.url("/rss.xml")));

    let report = refresh(&lib, RefreshTrigger::AllFeeds);
    assert_eq!(report.new_items, 0, "{report:?}");
    assert_eq!(lib.items_in_feed(feed.id).unwrap().len(), 20);
}

#[test]
fn retry_after_429() {
    let server = FixtureServer::start();
    server.set("/atom.xml", Response::atom(ATOM));
    let lib = library();
    let (feed, _) = subscribed(lib.subscribe(server.url("/atom.xml")));

    server.set(
        "/atom.xml",
        Response::status(429).header("Retry-After", "3600"),
    );
    let before = time::OffsetDateTime::now_utc().unix_timestamp() * 1000;
    let report = refresh(&lib, RefreshTrigger::AllFeeds);
    assert_eq!(report.failures.len(), 1);
    assert_eq!(
        report.failures[0].reason,
        format!("{HOST} asked kento to slow down; trying again later.")
    );
    let failing = feed_by_id(&lib, &feed.id);
    assert_eq!(failing.health, FeedHealth::Failing);
    let next = failing.next_attempt_at_millis.unwrap();
    assert!(
        (next - before - 3_600_000).abs() < 60_000,
        "next try in about an hour: {next} vs {before}"
    );

    let requests = server.requests().len();
    let report = refresh(&lib, RefreshTrigger::AllFeeds);
    assert_eq!(report.feeds_skipped, 1);
    assert_eq!(report.feeds_checked, 0);
    assert_eq!(
        server.requests().len(),
        requests,
        "no request while backing off"
    );
}

#[test]
fn retry_after_http_date() {
    let server = FixtureServer::start();
    server.set("/atom.xml", Response::atom(ATOM));
    let lib = library();
    let (feed, _) = subscribed(lib.subscribe(server.url("/atom.xml")));

    let at = time::OffsetDateTime::now_utc() + time::Duration::hours(3);
    let date = at
        .format(&time::format_description::well_known::Rfc2822)
        .unwrap()
        .replace("+0000", "GMT");
    server.set(
        "/atom.xml",
        Response::status(503).header("Retry-After", &date),
    );
    refresh(&lib, RefreshTrigger::AllFeeds);
    let next = feed_by_id(&lib, &feed.id).next_attempt_at_millis.unwrap();
    let expected = at.unix_timestamp() * 1000;
    assert!((next - expected).abs() < 2_000, "{next} vs {expected}");
}

#[test]
fn one_failing_feed_does_not_stop_others() {
    let server = FixtureServer::start();
    server.set(
        "/good",
        Response::atom(atom_with(&[("g1", "https://good.example/1")])),
    );
    server.set(
        "/bad",
        Response::atom(atom_with(&[("b1", "https://bad.example/1")])),
    );
    let lib = library();
    subscribed(lib.subscribe(server.url("/good")));
    let (bad, _) = subscribed(lib.subscribe(server.url("/bad")));

    server.set(
        "/good",
        Response::atom(atom_with(&[
            ("g2", "https://good.example/2"),
            ("g1", "https://good.example/1"),
        ])),
    );
    server.set("/bad", Response::status(500));
    let report = refresh(&lib, RefreshTrigger::AllFeeds);
    assert_eq!(report.feeds_checked, 2);
    assert_eq!(report.new_items, 1);
    assert_eq!(report.failures.len(), 1);
    assert_eq!(report.failures[0].feed_id, bad.id);
    assert_eq!(report.failures[0].title, "Generated");
    assert_eq!(
        report.failures[0].reason,
        format!("{HOST} answered with an error (500).")
    );
    assert!(!report.offline);
}

#[test]
fn offline_run_changes_no_health() {
    let lib = library();
    let before = {
        let server = FixtureServer::start();
        server.set("/atom.xml", Response::atom(ATOM));
        subscribed(lib.subscribe(server.url("/atom.xml"))).0
    };
    // The server is gone: every fetch is refused, as when offline.
    let report = refresh(&lib, RefreshTrigger::AllFeeds);
    assert!(report.offline, "{report:?}");
    assert_eq!(report.feeds_checked, 1);
    assert!(report.failures.is_empty());
    let after = feed_by_id(&lib, &before.id);
    assert_eq!(after.health, FeedHealth::Ok);
    assert_eq!(after.consecutive_failures, 0);
    assert_eq!(after.last_success_at_millis, before.last_success_at_millis);
}

#[test]
fn offline_run_writes_nothing() {
    let lib = library();
    let id = {
        let server = FixtureServer::start();
        server.set("/atom.xml", Response::atom(ATOM));
        subscribed(lib.subscribe(server.url("/atom.xml"))).0.id
    };
    let before = lib.stored_feed(&id);
    thread::sleep(Duration::from_millis(1100));
    let report = refresh(&lib, one(&id));
    assert!(report.offline);
    assert_eq!(lib.stored_feed(&id), before, "not even last_fetched_at");
}

#[test]
fn refresh_one_feed_in_backoff() {
    let server = FixtureServer::start();
    server.set("/atom.xml", Response::atom(ATOM));
    let lib = library();
    let (feed, _) = subscribed(lib.subscribe(server.url("/atom.xml")));
    server.set("/atom.xml", Response::status(500));
    refresh(&lib, RefreshTrigger::AllFeeds);
    assert_eq!(feed_by_id(&lib, &feed.id).health, FeedHealth::Failing);

    server.set("/atom.xml", Response::atom(ATOM));
    let report = refresh(&lib, RefreshTrigger::AllFeeds);
    assert_eq!(report.feeds_skipped, 1, "backing off");
    let report = refresh(&lib, one(&feed.id));
    assert_eq!(report.feeds_checked, 1);
    assert!(report.failures.is_empty());
    let healthy = feed_by_id(&lib, &feed.id);
    assert_eq!(healthy.health, FeedHealth::Ok);
    assert_eq!(healthy.next_attempt_at_millis, None);
}

#[test]
fn refresh_unknown_feed_is_one_failure() {
    let lib = library();
    for id in [uuid::Uuid::new_v4().to_string(), "not-an-id".to_owned()] {
        let report = refresh(&lib, one(&id));
        assert_eq!(report.failures.len(), 1);
        assert_eq!(report.failures[0].feed_id, id);
        assert_eq!(
            report.failures[0].reason,
            "This feed isn't in your library."
        );
    }
}

#[test]
fn automatic_skips_recently_checked() {
    let server = FixtureServer::start();
    server.set("/atom.xml", Response::atom(ATOM));
    let lib = library();
    subscribed(lib.subscribe(server.url("/atom.xml")));

    let report = refresh(&lib, RefreshTrigger::Automatic);
    assert_eq!(report.feeds_checked, 0);
    assert_eq!(report.feeds_skipped, 1);
    let report = refresh(&lib, RefreshTrigger::AllFeeds);
    assert_eq!(report.feeds_checked, 1);
}

#[test]
fn database_not_held_during_fetch() {
    let server = FixtureServer::start();
    server.set("/atom.xml", Response::atom(ATOM));
    let lib = gated_library();
    subscribed(lib.subscribe(server.url("/atom.xml")));
    let gate = Gate::new();
    server.set("/atom.xml", Response::atom(ATOM).held(&gate));

    let refreshing = spawn_refresh(&lib);
    server.wait_for_requests("/atom.xml", 2);
    let started = Instant::now();
    let inbox = lib.inbox();
    let waited = started.elapsed();
    gate.open();
    let report = refreshing.join().unwrap();
    assert_eq!(inbox.len(), 3);
    assert!(
        waited < Duration::from_millis(100),
        "inbox() took {waited:?}"
    );
    assert_eq!(report.feeds_checked, 1);
}

#[test]
fn cancel_keeps_completed_feeds() {
    let server = FixtureServer::start();
    server.set(
        "/fast",
        Response::atom(atom_with(&[("f1", "https://fast.example/1")])),
    );
    server.set(
        "/slow",
        Response::atom(atom_with(&[("s1", "https://slow.example/1")])),
    );
    let lib = gated_library();
    let (fast, _) = subscribed(lib.subscribe(server.url("/fast")));
    let (slow, _) = subscribed(lib.subscribe(server.url("/slow")));
    let gate = Gate::new();

    server.set(
        "/fast",
        Response::atom(atom_with(&[
            ("f2", "https://fast.example/2"),
            ("f1", "https://fast.example/1"),
        ])),
    );
    server.set(
        "/slow",
        Response::atom(atom_with(&[
            ("s2", "https://slow.example/2"),
            ("s1", "https://slow.example/1"),
        ]))
        .held(&gate),
    );
    let refreshing = spawn_refresh(&lib);
    let deadline = Instant::now() + Duration::from_secs(2);
    while lib.items_in_feed(fast.id.clone()).unwrap().len() < 2 {
        assert!(Instant::now() < deadline, "the fast feed was never applied");
        thread::sleep(Duration::from_millis(10));
    }
    lib.cancel_feed_refresh();
    gate.open();
    let report = refreshing.join().unwrap();

    assert!(report.cancelled);
    assert_eq!(report.new_items, 1);
    assert_eq!(lib.items_in_feed(fast.id).unwrap().len(), 2, "kept");
    assert_eq!(lib.items_in_feed(slow.id).unwrap().len(), 1, "not applied");
}

#[test]
fn restore_during_fetch_discards_results() {
    let server = FixtureServer::start();
    server.set(
        "/feed",
        Response::atom(atom_with(&[("a", "https://r.example/a")])),
    );
    let lib = gated_library();
    let (feed, _) = subscribed(lib.subscribe(server.url("/feed")));
    let backup = path_string(&lib.dir.file("backup.zip"));
    lib.export_backup(backup.clone(), None).unwrap();

    let gate = Gate::new();
    server.set(
        "/feed",
        Response::atom(atom_with(&[
            ("b", "https://r.example/b"),
            ("a", "https://r.example/a"),
        ]))
        .held(&gate),
    );
    let refreshing = spawn_refresh(&lib);
    // The refresh has planned and its fetch is in flight.
    server.wait_for_requests("/feed", 2);
    Arc::clone(&lib.lib)
        .prepare_restore(backup, None)
        .unwrap()
        .commit(false)
        .unwrap();
    gate.open();
    let report = refreshing.join().unwrap();

    assert_eq!(report.new_items, 0, "{report:?}");
    assert_eq!(titles_in_feed(&lib, &feed.id), ["a"]);
}

#[test]
fn permanent_redirect_updates_url() {
    let server = FixtureServer::start();
    server.set("/old", Response::atom(ATOM));
    let lib = library();
    let (feed, _) = subscribed(lib.subscribe(server.url("/old")));

    server.set("/old", Response::redirect(301, "/mid"));
    server.set("/mid", Response::redirect(308, "/new"));
    server.set("/new", Response::atom(ATOM));
    let report = refresh(&lib, RefreshTrigger::AllFeeds);
    assert!(report.failures.is_empty());
    assert_eq!(feed_by_id(&lib, &feed.id).url, server.url("/new"));
}

#[test]
fn temporary_redirect_keeps_url() {
    let server = FixtureServer::start();
    server.set("/old", Response::atom(ATOM));
    let lib = library();
    let (feed, _) = subscribed(lib.subscribe(server.url("/old")));

    server.set("/old", Response::redirect(301, "/mid"));
    server.set("/mid", Response::redirect(302, "/new"));
    server.set("/new", Response::atom(ATOM));
    refresh(&lib, RefreshTrigger::AllFeeds);
    assert_eq!(feed_by_id(&lib, &feed.id).url, server.url("/old"));
}

#[test]
fn second_refresh_reports_already_running() {
    let server = FixtureServer::start();
    server.set("/atom.xml", Response::atom(ATOM));
    let lib = gated_library();
    subscribed(lib.subscribe(server.url("/atom.xml")));
    let gate = Gate::new();
    server.set("/atom.xml", Response::atom(ATOM).held(&gate));

    let refreshing = spawn_refresh(&lib);
    server.wait_for_requests("/atom.xml", 2);
    let second = refresh(&lib, RefreshTrigger::AllFeeds);
    gate.open();
    assert!(second.already_running);
    assert_eq!(second.feeds_checked, 0);
    let first = refreshing.join().unwrap();
    assert!(!first.already_running);
    assert_eq!(first.feeds_checked, 1);
    assert!(!refresh(&lib, RefreshTrigger::AllFeeds).already_running);
}

#[test]
fn changed_guids_same_links_add_nothing() {
    let server = FixtureServer::start();
    server.set(
        "/feed",
        Response::atom(atom_with(&[
            ("g1", "https://c.example/1"),
            ("g2", "https://c.example/2"),
        ])),
    );
    let lib = library();
    subscribed(lib.subscribe(server.url("/feed")));
    server.set(
        "/feed",
        Response::atom(atom_with(&[
            ("x1", "https://c.example/1"),
            ("x2", "https://c.example/2"),
        ])),
    );
    assert_eq!(refresh(&lib, RefreshTrigger::AllFeeds).new_items, 0);
}

#[test]
fn reused_guid_is_seen() {
    let server = FixtureServer::start();
    server.set(
        "/feed",
        Response::atom(atom_with(&[("g1", "https://u.example/1")])),
    );
    let lib = library();
    subscribed(lib.subscribe(server.url("/feed")));
    server.set(
        "/feed",
        Response::atom(atom_with(&[("g1", "https://u.example/new")])),
    );
    assert_eq!(refresh(&lib, RefreshTrigger::AllFeeds).new_items, 0);
}

#[test]
fn unsubscribe_during_refresh_adds_nothing() {
    let server = FixtureServer::start();
    server.set(
        "/feed",
        Response::atom(atom_with(&[("a", "https://x.example/a")])),
    );
    let lib = gated_library();
    let (feed, _) = subscribed(lib.subscribe(server.url("/feed")));
    let gate = Gate::new();
    server.set(
        "/feed",
        Response::atom(atom_with(&[
            ("b", "https://x.example/b"),
            ("a", "https://x.example/a"),
        ]))
        .held(&gate),
    );
    let refreshing = spawn_refresh(&lib);
    server.wait_for_requests("/feed", 2);
    lib.unsubscribe(feed.id.clone()).unwrap();
    gate.open();
    let report = refreshing.join().unwrap();
    assert_eq!(report.new_items, 0);
    assert!(lib.items_in_feed(feed.id).unwrap().is_empty());
    assert!(lib.inbox().is_empty());
}

/// SC-003: with 500 feeds refreshing, the inbox and search stay under 100 ms,
/// and every entry is added once.
#[test]
#[ignore = "scale check; run with --ignored scale_500_feeds"]
fn scale_500_feeds() {
    const FEEDS: usize = 500;
    const ENTRIES: usize = 20;
    let server = FixtureServer::start();
    let lib = library();
    let setup = Instant::now();
    for f in 0..FEEDS {
        let path = format!("/f{f}");
        let entries: Vec<(String, String)> = (0..ENTRIES)
            .map(|e| {
                (
                    format!("f{f}-e{e}"),
                    format!("https://scale.example/{f}/{e}"),
                )
            })
            .collect();
        let refs: Vec<(&str, &str)> = entries
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        server.set(&path, Response::atom(atom_with(&refs[ENTRIES - 1..])));
        subscribed(lib.subscribe(server.url(&path)));
        server.set(
            &path,
            Response::atom(atom_with(&refs)).delay(Duration::from_millis(20)),
        );
    }
    assert_eq!(lib.feeds().len(), FEEDS);
    let setup = setup.elapsed();

    let started = Instant::now();
    let refreshing = spawn_refresh(&lib);
    let mut slowest_inbox = Duration::ZERO;
    let mut slowest_search = Duration::ZERO;
    let mut samples = 0;
    while !refreshing.is_finished() {
        let t = Instant::now();
        let _ = lib.inbox();
        slowest_inbox = slowest_inbox.max(t.elapsed());
        let t = Instant::now();
        let _ = lib.search("f1".to_owned());
        slowest_search = slowest_search.max(t.elapsed());
        samples += 1;
        thread::sleep(Duration::from_millis(20));
    }
    let report = refreshing.join().unwrap();
    let total = started.elapsed();
    println!(
        "scale_500_feeds: setup {setup:?}; refresh {total:?}; {samples} samples; \
         slowest inbox() {slowest_inbox:?}; slowest search() {slowest_search:?}; \
         {} checked, {} new",
        report.feeds_checked, report.new_items
    );
    assert_eq!(report.feeds_checked, u32::try_from(FEEDS).unwrap());
    assert_eq!(
        report.new_items,
        u32::try_from(FEEDS * (ENTRIES - 1)).unwrap()
    );
    assert!(report.failures.is_empty(), "{:?}", report.failures.first());
    assert_eq!(lib.inbox().len(), FEEDS * ENTRIES, "each entry added once");
    assert!(samples > 0);
    assert!(
        slowest_inbox < Duration::from_millis(100),
        "{slowest_inbox:?}"
    );
    assert!(
        slowest_search < Duration::from_millis(100),
        "{slowest_search:?}"
    );
    assert_eq!(refresh(&lib, RefreshTrigger::AllFeeds).new_items, 0);
}

// ---------------------------------------------------------------------------
// User story 3: subscribe from a website address (T031)
// ---------------------------------------------------------------------------

#[test]
fn subscribe_site_one() {
    let server = FixtureServer::start();
    server.set("/", Response::html(SITE_ONE));
    server.set("/atom.xml", Response::atom(ATOM));
    let lib = library();
    let (feed, new_items) = subscribed(lib.subscribe(server.url("/")));
    assert_eq!(feed.url, server.url("/atom.xml"));
    assert_eq!(new_items, 3);
}

#[test]
fn subscribe_site_one_with_base_href() {
    let server = FixtureServer::start();
    server.set("/page", Response::html(BASE_HREF));
    server.set("/sub/atom.xml", Response::atom(ATOM));
    let lib = library();
    let (feed, _) = subscribed(lib.subscribe(server.url("/page")));
    assert_eq!(feed.url, server.url("/sub/atom.xml"));
}

#[test]
fn subscribe_site_several() {
    let server = FixtureServer::start();
    server.set("/", Response::html(SITE_SEVERAL));
    let lib = library();
    match lib.subscribe(server.url("/")) {
        Ok(SubscribeOutcome::ChooseFeed { candidates }) => {
            let urls: Vec<&str> = candidates.iter().map(|c| c.url.as_str()).collect();
            assert_eq!(
                urls,
                [
                    server.url("/rss.xml"),
                    server.url("/atom.xml"),
                    server.url("/feed.json")
                ]
            );
            assert_eq!(candidates[0].title.as_deref(), Some("Posts"));
            assert!(candidates.iter().all(|c| c.subscribed_feed_id.is_none()));
        }
        other => panic!("expected ChooseFeed, got {other:?}"),
    }
    assert!(lib.feeds().is_empty());
}

#[test]
fn subscribe_site_none() {
    let server = FixtureServer::start();
    server.set("/", Response::html(SITE_NONE));
    let lib = library();
    assert!(matches!(
        lib.subscribe(server.url("/")),
        Err(SubscribeError::NoFeedFound { .. })
    ));
}

#[test]
fn candidates_mark_subscribed() {
    let server = FixtureServer::start();
    server.set("/", Response::html(SITE_SEVERAL));
    server.set("/atom.xml", Response::atom(ATOM));
    let lib = library();
    let (feed, _) = subscribed(lib.subscribe(server.url("/atom.xml")));
    match lib.subscribe(server.url("/")) {
        Ok(SubscribeOutcome::ChooseFeed { candidates }) => {
            let marked: Vec<Option<&str>> = candidates
                .iter()
                .map(|c| c.subscribed_feed_id.as_deref())
                .collect();
            assert_eq!(marked, [None, Some(feed.id.as_str()), None]);
        }
        other => panic!("expected ChooseFeed, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// User story 4: health and unsubscribe (T037)
// ---------------------------------------------------------------------------

#[test]
fn unsubscribe_summary_counts() {
    let server = FixtureServer::start();
    server.set("/atom.xml", Response::atom(ATOM));
    let lib = library();
    let (feed, _) = subscribed(lib.subscribe(server.url("/atom.xml")));
    let read = lib
        .inbox()
        .into_iter()
        .find(|i| i.title == "Atom two")
        .unwrap();
    lib.mark_read(read.id.clone()).unwrap();

    let summary = lib.unsubscribe(feed.id.clone()).unwrap();
    assert_eq!(summary.removed_items, 2);
    assert_eq!(summary.kept_items, 1);
    assert!(lib.feeds().is_empty());
    let kept = lib.item(read.id).unwrap();
    assert_eq!(kept.source_name.as_deref(), Some("Fixture Atom"));
    assert!(lib.sources().contains(&"Fixture Atom".to_owned()));

    assert!(matches!(
        lib.unsubscribe(uuid::Uuid::new_v4().to_string()),
        Err(KentoError::NotFound { .. })
    ));
    assert!(matches!(
        lib.unsubscribe("nope".to_owned()),
        Err(KentoError::InvalidInput { .. })
    ));
}

#[test]
fn items_in_feed_unknown_id() {
    let lib = library();
    assert!(matches!(
        lib.items_in_feed(uuid::Uuid::new_v4().to_string()),
        Err(KentoError::NotFound { .. })
    ));
    assert!(matches!(
        lib.items_in_feed("nope".to_owned()),
        Err(KentoError::InvalidInput { .. })
    ));
}

#[test]
fn health_reasons_in_plain_words() {
    let server = FixtureServer::start();
    let lib = library();
    let big = {
        let mut b = ATOM.to_vec();
        b.extend(vec![b' '; 300 * 1024]);
        b
    };
    let cases: Vec<(&str, Response, String)> = vec![
        (
            "/gone404",
            Response::status(404),
            format!("{HOST} says this feed no longer exists (404)."),
        ),
        (
            "/gone410",
            Response::status(410),
            format!("{HOST} says this feed no longer exists (410)."),
        ),
        (
            "/busy503",
            Response::status(503),
            format!("{HOST} asked kento to slow down; trying again later."),
        ),
        (
            "/err500",
            Response::status(500),
            format!("{HOST} answered with an error (500)."),
        ),
        (
            "/slow",
            Response::atom(ATOM).delay(Duration::from_secs(3)),
            format!("{HOST} took too long to answer."),
        ),
        (
            "/big",
            Response::atom(big),
            "The feed is larger than kento accepts (256 KB).".to_owned(),
        ),
        (
            "/text",
            Response::ok("text/plain", NOT_A_FEED),
            "This address isn't a feed any more.".to_owned(),
        ),
        (
            "/loop",
            Response::redirect(302, "/loop"),
            format!("{HOST} redirects too many times."),
        ),
        (
            "/ftp",
            Response::redirect(301, "ftp://example.com/feed"),
            "The feed address isn't a web address kento can fetch.".to_owned(),
        ),
    ];
    let mut ids = Vec::new();
    for (i, (path, _, _)) in cases.iter().enumerate() {
        let link = format!("https://health.example/{i}");
        server.set(path, Response::atom(atom_with(&[(path, &link)])));
        ids.push(subscribed(lib.subscribe(server.url(path))).0.id);
    }
    // A feed on a server that has gone away, in a run where others connect.
    let gone_id = {
        let gone = FixtureServer::start();
        gone.set(
            "/feed",
            Response::atom(atom_with(&[("gone", "https://gone.example/1")])),
        );
        subscribed(lib.subscribe(gone.url("/feed"))).0.id
    };
    for (path, response, _) in &cases {
        server.set(path, response.clone());
    }

    let report = refresh(&lib, RefreshTrigger::AllFeeds);
    assert!(!report.offline);
    assert_eq!(report.failures.len(), cases.len() + 1);
    for ((path, _, reason), id) in cases.iter().zip(&ids) {
        let feed = feed_by_id(&lib, id);
        assert_eq!(feed.health, FeedHealth::Failing, "{path}");
        assert_eq!(feed.consecutive_failures, 1, "{path}");
        assert_eq!(feed.last_error.as_deref(), Some(reason.as_str()), "{path}");
        assert_eq!(&lib.stored_feed(id).last_error.unwrap(), reason, "{path}");
    }
    let gone = feed_by_id(&lib, &gone_id);
    assert_eq!(
        gone.last_error.as_deref(),
        Some(format!("Couldn't connect to {HOST}.").as_str())
    );
}

#[test]
fn feeds_sorted_case_insensitively() {
    let server = FixtureServer::start();
    server.set("/b", Response::atom(ATOM));
    server.set(
        "/a",
        Response::atom(
            String::from_utf8(atom_with(&[("x", "https://s.example/x")]))
                .unwrap()
                .replace("<title>Generated</title>", "<title>alpha</title>"),
        ),
    );
    let lib = library();
    subscribed(lib.subscribe(server.url("/b")));
    subscribed(lib.subscribe(server.url("/a")));
    let titles: Vec<String> = lib.feeds().into_iter().map(|f| f.title).collect();
    assert_eq!(titles, ["alpha", "Fixture Atom"]);
    assert!(lib.feed_folders().is_empty());
    assert!(lib.feeds().iter().all(|f| f.folder_id.is_none()));
    assert!(lib.feeds().iter().all(|f| f.last_error.is_none()));
}
