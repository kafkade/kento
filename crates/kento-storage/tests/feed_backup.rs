//! Backups carry feed subscriptions in full (spec 002, task T008): unsubscribed
//! feeds and the entries a first fetch skipped round-trip, and a backup made
//! before schema 18 restores with the defaults.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Cursor, Read, Write};

use kento_core::model::Feed;
use kento_storage::{Database, FeedEntry, FeedFetchResult, backup};
use time::OffsetDateTime;
use uuid::Uuid;

fn feed(url: &str) -> Feed {
    let now = OffsetDateTime::now_utc();
    Feed {
        id: Uuid::new_v4(),
        title: format!("Feed {url}"),
        url: url.to_owned(),
        site_url: None,
        description: None,
        etag: None,
        last_modified_header: None,
        error_count: 0,
        last_error: None,
        last_fetched_at: None,
        last_successful_fetch_at: None,
        folder_id: None,
        created_at: now,
        updated_at: now,
        unsubscribed_at: None,
        next_attempt_at: None,
        needs_first_fetch: false,
    }
}

fn entries(n: usize) -> Vec<FeedEntry> {
    (0..n)
        .map(|i| FeedEntry {
            guid: Some(format!("g{i}")),
            url: Some(format!("https://a.example/{i}")),
            title: format!("Entry {i}"),
            author: None,
            summary: None,
            content_text: Some("text".to_owned()),
            published_at: None,
        })
        .collect()
}

/// A library with an active feed (with skipped entries) and an unsubscribed
/// feed that still labels a kept, tagged item.
fn library() -> (Database, Feed, Feed) {
    let db = Database::open_in_memory().unwrap();
    let now = OffsetDateTime::now_utc();
    let mut active = feed("https://a.example/feed");
    active.needs_first_fetch = true;
    db.insert_feed(&active).unwrap();
    let result = FeedFetchResult::Fetched {
        entries: entries(25),
        etag: None,
        last_modified: None,
        new_url: None,
    };
    db.apply_feed_fetch(active.id, &result, now).unwrap();

    let gone = feed("https://b.example/feed");
    db.insert_feed(&gone).unwrap();
    let result = FeedFetchResult::Fetched {
        entries: vec![FeedEntry {
            guid: Some("kept".to_owned()),
            url: Some("https://b.example/kept".to_owned()),
            title: "Kept".to_owned(),
            author: None,
            summary: None,
            content_text: None,
            published_at: None,
        }],
        etag: None,
        last_modified: None,
        new_url: None,
    };
    db.apply_feed_fetch(gone.id, &result, now).unwrap();
    let kept = db.list_items_in_feed(gone.id).unwrap()[0].id;
    let tag = db.get_or_create_tag("keep").unwrap();
    db.tag_content_item(kept, tag.id).unwrap();
    db.unsubscribe_feed(gone.id, now).unwrap();
    (db, active, gone)
}

fn export(db: &Database) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    backup::export(db, &mut buf).unwrap();
    buf.into_inner()
}

#[test]
fn backup_round_trip_keeps_unsubscribed_feeds_and_skipped_entries() {
    let (src, active, gone) = library();
    let archive = export(&src);

    let dst = Database::open_in_memory().unwrap();
    backup::restore(&dst, Cursor::new(archive)).unwrap();

    assert_eq!(dst.list_all_feeds().unwrap(), src.list_all_feeds().unwrap());
    assert_eq!(
        dst.list_all_feed_skipped_entries().unwrap(),
        src.list_all_feed_skipped_entries().unwrap()
    );
    assert_eq!(dst.list_all_feed_skipped_entries().unwrap().len(), 5);
    assert_eq!(
        dst.list_feeds()
            .unwrap()
            .into_iter()
            .map(|f| f.id)
            .collect::<Vec<_>>(),
        [active.id]
    );
    assert!(dst.get_feed(gone.id).unwrap().unsubscribed_at.is_some());
    assert_eq!(dst.list_items_in_feed(gone.id).unwrap().len(), 1);
}

/// Rewrite an archive as a build before schema 18 would have written it.
fn as_pre_v18(archive: &[u8]) -> Vec<u8> {
    let mut input = zip::ZipArchive::new(Cursor::new(archive)).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for i in 0..input.len() {
        let mut file = input.by_index(i).unwrap();
        let name = file.name().unwrap().into_owned();
        if name == "feed_skipped_entries.json" {
            continue;
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        let mut json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        if name == "manifest.json" {
            json["schema_version"] = 17.into();
        }
        if name == "feeds.json" {
            for feed in json.as_array_mut().unwrap() {
                let obj = feed.as_object_mut().unwrap();
                for key in [
                    "last_successful_fetch_at",
                    "unsubscribed_at",
                    "next_attempt_at",
                    "needs_first_fetch",
                ] {
                    obj.remove(key);
                }
            }
        }
        out.start_file(name, opts).unwrap();
        out.write_all(&serde_json::to_vec(&json).unwrap()).unwrap();
    }
    out.finish().unwrap().into_inner()
}

#[test]
fn backup_from_before_v18_restores_with_defaults() {
    let (src, _, _) = library();
    let archive = as_pre_v18(&export(&src));

    let dst = Database::open_in_memory().unwrap();
    backup::restore(&dst, Cursor::new(archive)).unwrap();

    let feeds = dst.list_all_feeds().unwrap();
    assert_eq!(feeds.len(), 2);
    for feed in &feeds {
        assert_eq!(feed.unsubscribed_at, None);
        assert_eq!(feed.next_attempt_at, None);
        assert!(!feed.needs_first_fetch);
    }
    assert!(dst.list_all_feed_skipped_entries().unwrap().is_empty());
}
