//! Shared fixtures for the restore tests (tasks T015): a seeded on-disk library
//! with every record kind, table dumps for record-for-record comparison, and
//! builders for refused archives.

#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::missing_panics_doc
)]

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use kento_core::content_type::ContentType;
use kento_core::fsrs::{CardState, Rating};
use kento_core::model::{
    BookmarkMeta, Collection, ContentItem, Feed, FeedFolder, FeedItemMeta, Note, ReviewCard,
    ReviewLog, Tag,
};
use kento_core::rule::{ContentRule, RuleAction};
use kento_core::status::DocumentStatus;
use kento_storage::Database;
use kento_storage::backup;
use kento_storage::restore::REPLACED_TABLES;
use time::OffsetDateTime;
use uuid::Uuid;

pub const PASSPHRASE: &str = "correct horse battery staple";

/// Tables a backup archive carries; a restored library must match these.
pub const BACKUP_TABLES: &[&str] = &[
    "feed_folders",
    "feeds",
    "feed_skipped_entries",
    "content_items",
    "content_items_fts",
    "bookmark_meta",
    "feed_item_meta",
    "highlight_meta",
    "notes",
    "tags",
    "content_item_tags",
    "collections",
    "content_item_collections",
    "review_cards",
    "review_logs",
    "content_rules",
];

/// A temporary directory removed on drop.
pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("kento-{label}-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// The library file inside this directory.
    pub fn db(&self) -> PathBuf {
        self.0.join("kento.db")
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn path_string(path: &Path) -> String {
    path.to_str().unwrap().to_owned()
}

/// Seed `db` with one of every record kind the spec lists (FR-006): items with
/// extracted text, highlights, notes, tags, nested collections, feeds in
/// folders, rules, and review cards with logs. `label` makes titles distinct
/// between two seeded libraries.
#[allow(clippy::too_many_lines)]
pub fn seed(db: &Database, label: &str) {
    let now = OffsetDateTime::now_utc();

    let folder = FeedFolder {
        id: Uuid::new_v4(),
        name: format!("{label} folder"),
        parent_id: None,
        created_at: now,
        updated_at: now,
    };
    db.insert_feed_folder(&folder).unwrap();
    let feed = Feed {
        id: Uuid::new_v4(),
        url: format!("https://example.com/{label}/feed.xml"),
        title: format!("{label} feed"),
        site_url: Some("https://example.com".to_owned()),
        description: None,
        folder_id: Some(folder.id),
        last_fetched_at: None,
        last_successful_fetch_at: None,
        unsubscribed_at: None,
        next_attempt_at: None,
        needs_first_fetch: true,
        created_at: now,
        updated_at: now,
        etag: Some("W/\"1\"".to_owned()),
        last_modified_header: None,
        error_count: 0,
        last_error: None,
    };
    db.insert_feed(&feed).unwrap();

    let item = ContentItem {
        id: Uuid::new_v4(),
        url: Some(format!("https://example.com/{label}/post")),
        title: format!("{label} post"),
        author: Some("Author".to_owned()),
        content_type: ContentType::Article,
        status: DocumentStatus::Inbox,
        content_text: Some("The quick brown fox jumps over the lazy dog.".to_owned()),
        excerpt: Some("excerpt".to_owned()),
        published_at: Some(now),
        created_at: now,
        updated_at: now,
        read_at: None,
    };
    db.insert_content_item(&item).unwrap();
    db.insert_feed_item_meta(&FeedItemMeta {
        content_item_id: item.id,
        feed_id: feed.id,
        guid: Some(format!("{label}-guid")),
        summary: None,
    })
    .unwrap();
    // A first fetch (spec 002 D1) whose 20 kept entries are the post above,
    // already in the library, so only the 21st is recorded as skipped.
    let entry = |guid: String, url: String| kento_storage::FeedEntry {
        guid: Some(guid),
        url: Some(url),
        title: "entry".to_owned(),
        author: None,
        summary: None,
        content_text: None,
        published_at: None,
    };
    let mut entries: Vec<_> = (0..20)
        .map(|_| {
            entry(
                format!("{label}-guid"),
                format!("https://example.com/{label}/post"),
            )
        })
        .collect();
    entries.push(entry(
        format!("{label}-skipped"),
        format!("https://example.com/{label}/skipped"),
    ));
    db.apply_feed_fetch(
        feed.id,
        &kento_storage::FeedFetchResult::Fetched {
            entries,
            etag: feed.etag.clone(),
            last_modified: None,
            new_url: None,
        },
        now,
    )
    .unwrap();

    let bookmark = ContentItem {
        id: Uuid::new_v4(),
        url: Some(format!("https://example.com/{label}/saved")),
        title: format!("{label} bookmark"),
        author: None,
        content_type: ContentType::Bookmark,
        status: DocumentStatus::Later,
        content_text: None,
        excerpt: None,
        published_at: None,
        created_at: now,
        updated_at: now,
        read_at: Some(now),
    };
    db.insert_content_item(&bookmark).unwrap();
    db.insert_bookmark_meta(&BookmarkMeta {
        content_item_id: bookmark.id,
        original_url: bookmark.url.clone(),
        saved_from: Some("share".to_owned()),
        thumbnail_url: None,
        description: None,
        site_name: None,
        favicon_url: None,
    })
    .unwrap();

    let highlight = db
        .create_highlight(item.id, "quick brown fox", Some("a note"), Some("yellow"))
        .unwrap();
    db.insert_note(&Note {
        id: Uuid::new_v4(),
        content_item_id: item.id,
        body: format!("{label} note body"),
        created_at: now,
        updated_at: now,
    })
    .unwrap();

    let tag = Tag {
        id: Uuid::new_v4(),
        name: format!("{label}-tag"),
        created_at: now,
    };
    db.insert_tag(&tag).unwrap();
    db.tag_content_item(item.id, tag.id).unwrap();

    let parent = Collection {
        id: Uuid::new_v4(),
        name: format!("{label} parent"),
        parent_id: None,
        sort_order: 1,
        is_smart: false,
        filter_query: None,
        created_at: now,
        updated_at: now,
    };
    db.insert_collection(&parent).unwrap();
    let child = Collection {
        id: Uuid::new_v4(),
        name: format!("{label} child"),
        parent_id: Some(parent.id),
        sort_order: 2,
        ..parent.clone()
    };
    db.insert_collection(&child).unwrap();
    db.add_to_collection(item.id, child.id, 0).unwrap();
    db.add_to_collection(bookmark.id, child.id, 1).unwrap();

    db.insert_rule(&ContentRule {
        id: Uuid::new_v4(),
        name: format!("{label} rule"),
        enabled: true,
        priority: 1,
        filter_query: "fox".to_owned(),
        actions: vec![RuleAction::AddTag("auto".to_owned())],
        created_at: now,
        updated_at: now,
    })
    .unwrap();

    let card = ReviewCard {
        id: Uuid::new_v4(),
        content_item_id: highlight.id,
        state: CardState::Review,
        stability: Some(3.5),
        difficulty: Some(5.1),
        due_at: now,
        last_reviewed_at: Some(now),
        review_count: 2,
        lapse_count: 0,
        scheduled_days: Some(3.0),
        created_at: now,
        updated_at: now,
    };
    db.insert_review_card(&card).unwrap();
    db.insert_review_log(&ReviewLog {
        id: Uuid::new_v4(),
        card_id: card.id,
        rating: Rating::Good,
        state_before: CardState::Learning,
        stability_before: Some(1.0),
        difficulty_before: Some(5.0),
        state_after: CardState::Review,
        stability_after: 3.5,
        difficulty_after: 5.1,
        elapsed_days: 1.0,
        scheduled_days: 3.0,
        reviewed_at: now,
    })
    .unwrap();
}

/// Create a seeded library file at `path`.
pub fn seed_file(path: &Path, label: &str) {
    let db = Database::open(path).unwrap();
    seed(&db, label);
}

/// Write a plain backup of the library file at `db_path` to `archive`.
pub fn backup_file(db_path: &Path, archive: &Path) {
    let db = Database::open(db_path).unwrap();
    let file = std::fs::File::create(archive).unwrap();
    backup::export(&db, file).unwrap();
}

/// Write a passphrase-protected backup of the library at `db_path`.
pub fn protected_backup_file(db_path: &Path, archive: &Path) {
    let db = Database::open(db_path).unwrap();
    let file = std::fs::File::create(archive).unwrap();
    backup::export_encrypted(&db, file, PASSPHRASE.as_bytes()).unwrap();
}

/// A table dump: table name → sorted rows rendered as text.
pub type Dump = BTreeMap<String, Vec<String>>;

fn dump_tables(path: &Path, tables: &[&str]) -> Dump {
    let conn = rusqlite::Connection::open(path).unwrap();
    let mut out = Dump::new();
    for table in tables {
        let mut stmt = conn.prepare(&format!("SELECT * FROM {table}")).unwrap();
        let columns = stmt.column_count();
        let mut rows: Vec<String> = stmt
            .query_map([], |row| {
                let mut cells = Vec::with_capacity(columns);
                for i in 0..columns {
                    cells.push(format!("{:?}", row.get_ref(i)?));
                }
                Ok(cells.join("|"))
            })
            .unwrap()
            .map(Result::unwrap)
            .collect();
        rows.sort();
        out.insert((*table).to_owned(), rows);
    }
    out
}

/// Every table a restore replaces, including sync and local state.
pub fn dump(path: &Path) -> Dump {
    dump_tables(path, REPLACED_TABLES)
}

/// Only the tables a backup carries (what a restore must reproduce).
pub fn dump_records(path: &Path) -> Dump {
    dump_tables(path, BACKUP_TABLES)
}

/// Rebuild a backup archive with `edit` applied to each entry (return `None`
/// to drop it).
pub fn rewrite_archive(
    archive: &Path,
    out: &Path,
    edit: impl Fn(&str, Vec<u8>) -> Option<Vec<u8>>,
) {
    let bytes = std::fs::read(archive).unwrap();
    let mut src = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for i in 0..src.len() {
        let mut entry = src.by_index(i).unwrap();
        let name = entry.name().unwrap().to_string();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        if let Some(data) = edit(&name, data) {
            zip.start_file(name, opts).unwrap();
            zip.write_all(&data).unwrap();
        }
    }
    std::fs::write(out, zip.finish().unwrap().into_inner()).unwrap();
}

/// The refused-archive cases (spec FR-005) built from a real backup at
/// `good`, each written into `dir`. Returns `(label, path)`.
pub fn bad_archives(good: &Path, dir: &Path) -> Vec<(&'static str, PathBuf)> {
    let mut out = Vec::new();

    let text = dir.join("not-a-backup.zip");
    std::fs::write(&text, b"this is not an archive").unwrap();
    out.push(("not_a_backup", text));

    let foreign = dir.join("foreign.zip");
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("readme.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"hello").unwrap();
    std::fs::write(&foreign, zip.finish().unwrap().into_inner()).unwrap();
    out.push(("foreign_zip", foreign));

    let bytes = std::fs::read(good).unwrap();
    let truncated = dir.join("truncated.zip");
    std::fs::write(&truncated, &bytes[..bytes.len() / 2]).unwrap();
    out.push(("truncated", truncated));

    let missing = dir.join("missing-entry.zip");
    rewrite_archive(good, &missing, |name, data| {
        (name != "content_items.json").then_some(data)
    });
    out.push(("missing_entry", missing));

    let newer = dir.join("newer.zip");
    rewrite_archive(good, &newer, |name, data| {
        if name == "manifest.json" {
            let mut m: serde_json::Value = serde_json::from_slice(&data).unwrap();
            m["schema_version"] = serde_json::json!(9_999);
            Some(serde_json::to_vec(&m).unwrap())
        } else {
            Some(data)
        }
    });
    out.push(("newer", newer));

    out
}

/// An archive of an empty library.
pub fn empty_backup(dir: &Path) -> PathBuf {
    let db_path = dir.join("empty-src.db");
    let archive = dir.join("empty.zip");
    backup_file(&db_path, &archive);
    archive
}

/// Files left in `<dir>/restore-staging/`.
pub fn staging_files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir.join("restore-staging"))
        .map(|rd| rd.map(|e| e.unwrap().path()).collect())
        .unwrap_or_default()
}
