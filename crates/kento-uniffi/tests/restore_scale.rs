//! Scale check for SC-003 (alpha size: 20,000 items, 500 feeds, 5,000
//! highlights). Ignored by default; run in release and record the numbers:
//!
//! ```sh
//! /usr/bin/time -l cargo test -p kento-uniffi --release --all-features \
//!   --test restore_scale -- --ignored --nocapture
//! ```
//!
//! `/usr/bin/time -l` reports the peak resident memory of the whole run.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::cast_precision_loss)]

mod common;

use std::time::Instant;

use common::{PASSPHRASE, TempDir, path_string};
use kento_core::content_type::ContentType;
use kento_core::model::{ContentItem, Feed};
use kento_core::status::DocumentStatus;
use kento_storage::Database;
use kento_storage::StorageError;
use kento_uniffi::Library;
use time::OffsetDateTime;
use uuid::Uuid;

const ITEMS: usize = 20_000;
const FEEDS: usize = 500;
const HIGHLIGHTS: usize = 5_000;

fn build_alpha_library(db: &Database) {
    let now = OffsetDateTime::now_utc();
    let body = "Lorem ipsum dolor sit amet, consectetur adipiscing elit. ".repeat(60);
    db.in_transaction(|db| {
        for f in 0..FEEDS {
            db.insert_feed(&Feed {
                id: Uuid::new_v4(),
                url: format!("https://example.com/{f}/feed.xml"),
                title: format!("Feed {f}"),
                site_url: None,
                description: None,
                folder_id: None,
                last_fetched_at: None,
                last_successful_fetch_at: None,
                unsubscribed_at: None,
                next_attempt_at: None,
                needs_first_fetch: false,
                created_at: now,
                updated_at: now,
                etag: None,
                last_modified_header: None,
                error_count: 0,
                last_error: None,
            })?;
        }
        let mut ids = Vec::with_capacity(ITEMS);
        for i in 0..ITEMS {
            let id = Uuid::new_v4();
            db.insert_content_item(&ContentItem {
                id,
                url: Some(format!("https://example.com/post/{i}")),
                title: format!("Post {i}"),
                author: None,
                content_type: ContentType::Article,
                status: DocumentStatus::Inbox,
                content_text: Some(format!("{body} marker{i}")),
                excerpt: None,
                published_at: None,
                created_at: now,
                updated_at: now,
                read_at: None,
            })?;
            ids.push(id);
        }
        for (h, id) in ids.iter().take(HIGHLIGHTS).enumerate() {
            db.create_highlight(*id, &format!("marker{h}"), None, None)?;
        }
        Ok::<(), StorageError>(())
    })
    .unwrap();
}

fn step<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let value = f();
    println!("{label:<28} {:>8.2} s", start.elapsed().as_secs_f64());
    value
}

#[test]
#[ignore = "slow: alpha-size scale run (SC-003); run manually in release"]
fn alpha_size_backup_restore_undo() {
    let dir = TempDir::new("restore-scale");
    step("build library", || {
        build_alpha_library(&Database::open(&dir.db()).unwrap());
    });
    let db_bytes = std::fs::metadata(dir.db()).unwrap().len();
    println!("{:<28} {:>8.1} MB", "library size", db_bytes as f64 / 1e6);

    let lib = Library::open(path_string(&dir.db())).unwrap();
    let plain = dir.file("alpha.zip");
    let protected = dir.file("alpha.kentobackup");
    step("backup (plain)", || {
        lib.export_backup(path_string(&plain), None).unwrap();
    });
    step("backup (passphrase)", || {
        lib.export_backup(path_string(&protected), Some(PASSPHRASE.to_owned()))
            .unwrap();
    });
    println!(
        "{:<28} {:>8.1} MB",
        "backup size",
        std::fs::metadata(&plain).unwrap().len() as f64 / 1e6
    );

    let pending = step("prepare (plain)", || {
        lib.clone()
            .prepare_restore(path_string(&plain), None)
            .unwrap()
    });
    pending.cancel();
    let pending = step("prepare (passphrase)", || {
        lib.clone()
            .prepare_restore(path_string(&protected), Some(PASSPHRASE.to_owned()))
            .unwrap()
    });
    let summary = step("commit, keeping previous", || pending.commit(true).unwrap());
    assert_eq!(summary.highlights as usize, HIGHLIGHTS);
    assert_eq!(summary.feeds as usize, FEEDS);
    step("undo", || {
        lib.undo_last_restore().unwrap();
    });
}
