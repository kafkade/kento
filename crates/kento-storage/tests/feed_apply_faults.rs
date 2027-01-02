//! Applying a feed's fetch is atomic (spec 002 SC-007, task T011). The test
//! re-runs this binary as a child process that aborts inside the apply
//! transaction (`KENTO_FAULT_AT=feed_apply`, feature `fault-injection`), then
//! reopens the library and checks the feed is untouched.

#![cfg(feature = "fault-injection")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::Command;

use kento_core::model::Feed;
use kento_storage::{Database, FeedEntry, FeedFetchResult};
use time::OffsetDateTime;
use uuid::Uuid;

const DIR: &str = "KENTO_FEED_FAULT_DIR";
const FEED: &str = "KENTO_FEED_FAULT_ID";

fn fetched() -> FeedFetchResult {
    FeedFetchResult::Fetched {
        entries: (0..25)
            .map(|i| FeedEntry {
                guid: Some(format!("g{i}")),
                url: Some(format!("https://a.example/{i}")),
                title: format!("Entry {i}"),
                author: None,
                summary: None,
                content_text: None,
                published_at: None,
            })
            .collect(),
        etag: Some("\"new\"".to_owned()),
        last_modified: None,
        new_url: None,
    }
}

/// Entry point for the child process; a no-op in a normal test run.
#[test]
fn fault_child() {
    let Ok(dir) = std::env::var(DIR) else {
        return;
    };
    let id = Uuid::parse_str(&std::env::var(FEED).unwrap()).unwrap();
    let db = Database::open(&PathBuf::from(dir).join("kento.db")).unwrap();
    db.apply_feed_fetch(id, &fetched(), OffsetDateTime::now_utc())
        .unwrap();
}

#[cfg(unix)]
fn aborted(status: std::process::ExitStatus) -> bool {
    use std::os::unix::process::ExitStatusExt;
    status.signal() == Some(6)
}

#[cfg(windows)]
fn aborted(status: std::process::ExitStatus) -> bool {
    #[allow(clippy::cast_possible_wrap)]
    const STATUS_STACK_BUFFER_OVERRUN: i32 = 0xC000_0409_u32 as i32;
    status.code() == Some(STATUS_STACK_BUFFER_OVERRUN)
}

fn run_child(dir: &Path, feed: Uuid) {
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "fault_child", "--nocapture", "--test-threads=1"])
        .env(DIR, dir)
        .env(FEED, feed.to_string())
        .env("KENTO_FAULT_AT", "feed_apply")
        .status()
        .unwrap();
    assert!(
        aborted(status),
        "the child exited with {status} instead of aborting"
    );
}

#[test]
fn apply_is_atomic() {
    let dir = std::env::temp_dir().join(format!("kento-feed-fault-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("kento.db");
    let now = OffsetDateTime::now_utc();
    let feed = Feed {
        id: Uuid::new_v4(),
        title: "A feed".to_owned(),
        url: "https://a.example/feed".to_owned(),
        site_url: None,
        description: None,
        etag: Some("\"old\"".to_owned()),
        last_modified_header: None,
        error_count: 2,
        last_error: Some("a.example took too long to answer.".to_owned()),
        last_fetched_at: None,
        last_successful_fetch_at: None,
        folder_id: None,
        created_at: now,
        updated_at: now,
        unsubscribed_at: None,
        next_attempt_at: None,
        needs_first_fetch: true,
    };
    let before = {
        let db = Database::open(&path).unwrap();
        db.insert_feed(&feed).unwrap();
        db.get_feed(feed.id).unwrap()
    };

    run_child(&dir, feed.id);

    let db = Database::open(&path).unwrap();
    assert_eq!(db.get_feed(feed.id).unwrap(), before, "feed row untouched");
    assert!(db.list_items_in_feed(feed.id).unwrap().is_empty());
    assert!(db.list_all_content_items().unwrap().is_empty());
    assert!(db.list_all_feed_skipped_entries().unwrap().is_empty());

    // Without the fault, the same apply goes through.
    db.apply_feed_fetch(feed.id, &fetched(), now).unwrap();
    assert_eq!(db.list_items_in_feed(feed.id).unwrap().len(), 20);

    drop(db);
    let _ = std::fs::remove_dir_all(dir);
}
