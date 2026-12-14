//! Typed refusal reasons for backup restore (`BackupError`, spec FR-005,
//! data-model.md `BackupArchive`). Each bad input maps to exactly one case.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Cursor, Read, Write};

use kento_core::content_type::ContentType;
use kento_core::model::ContentItem;
use kento_core::status::DocumentStatus;
use kento_storage::Database;
use kento_storage::backup::{BackupError, export, export_encrypted, restore, restore_encrypted};
use time::OffsetDateTime;
use uuid::Uuid;

const PASSPHRASE: &[u8] = b"correct horse battery staple";

fn seeded_db() -> Database {
    let db = Database::open_in_memory().unwrap();
    let now = OffsetDateTime::now_utc();
    let item = ContentItem {
        id: Uuid::new_v4(),
        url: Some("https://example.com/post".to_owned()),
        title: "Post".to_owned(),
        author: None,
        content_type: ContentType::Article,
        status: DocumentStatus::Inbox,
        content_text: Some("The quick brown fox jumps.".to_owned()),
        excerpt: None,
        published_at: None,
        created_at: now,
        updated_at: now,
        read_at: None,
    };
    db.insert_content_item(&item).unwrap();
    db.create_highlight(item.id, "quick brown fox", None, None)
        .unwrap();
    db.create_highlight(item.id, "jumps", Some("a note"), None)
        .unwrap();
    db
}

fn plain_backup(db: &Database) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    export(db, &mut buf).unwrap();
    buf.into_inner()
}

/// Rebuild `archive` with `edit` applied to each entry's bytes (return `None`
/// to drop the entry).
fn rewrite(archive: &[u8], edit: impl Fn(&str, Vec<u8>) -> Option<Vec<u8>>) -> Vec<u8> {
    let mut src = zip::ZipArchive::new(Cursor::new(archive)).unwrap();
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for i in 0..src.len() {
        let mut entry = src.by_index(i).unwrap();
        let name = entry.name().unwrap().to_string();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        if let Some(bytes) = edit(&name, bytes) {
            out.start_file(name, opts).unwrap();
            out.write_all(&bytes).unwrap();
        }
    }
    out.finish().unwrap().into_inner()
}

fn restore_err(bytes: Vec<u8>) -> BackupError {
    let dst = Database::open_in_memory().unwrap();
    let err = restore(&dst, Cursor::new(bytes)).expect_err("restore must be refused");
    assert!(
        dst.list_all_content_items().unwrap().is_empty(),
        "a refused restore must not write anything"
    );
    err
}

#[test]
fn non_zip_file_is_not_a_backup() {
    let err = restore_err(b"just some text, not an archive".to_vec());
    assert!(matches!(err, BackupError::NotABackup), "{err:?}");
}

#[test]
fn zip_without_kento_manifest_is_not_a_backup() {
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    out.start_file("notes.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    out.write_all(b"hello").unwrap();
    let bytes = out.finish().unwrap().into_inner();
    assert!(matches!(restore_err(bytes), BackupError::NotABackup));
}

#[test]
fn foreign_manifest_app_is_not_a_backup() {
    let bytes = rewrite(&plain_backup(&seeded_db()), |name, bytes| {
        if name == "manifest.json" {
            let text = String::from_utf8(bytes).unwrap();
            Some(text.replace("\"kento\"", "\"other\"").into_bytes())
        } else {
            Some(bytes)
        }
    });
    assert!(matches!(restore_err(bytes), BackupError::NotABackup));
}

#[test]
fn newer_schema_version_is_refused() {
    let current = Database::open_in_memory()
        .unwrap()
        .schema_version()
        .unwrap();
    let bytes = rewrite(&plain_backup(&seeded_db()), |name, bytes| {
        if name == "manifest.json" {
            let mut manifest: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            manifest["schema_version"] = serde_json::json!(current + 1);
            Some(serde_json::to_vec(&manifest).unwrap())
        } else {
            Some(bytes)
        }
    });
    match restore_err(bytes) {
        BackupError::NewerVersion { backup, supported } => {
            assert_eq!(backup, current + 1);
            assert_eq!(supported, current);
        }
        other => unreachable!("expected NewerVersion, got {other:?}"),
    }
}

#[test]
fn truncated_zip_is_damaged() {
    let bytes = plain_backup(&seeded_db());
    let truncated = bytes[..bytes.len() / 2].to_vec();
    assert!(matches!(restore_err(truncated), BackupError::Damaged(_)));
}

#[test]
fn missing_required_entry_is_damaged() {
    let bytes = rewrite(&plain_backup(&seeded_db()), |name, bytes| {
        (name != "content_items.json").then_some(bytes)
    });
    assert!(matches!(restore_err(bytes), BackupError::Damaged(_)));
}

#[test]
fn malformed_entry_is_damaged() {
    let bytes = rewrite(&plain_backup(&seeded_db()), |name, bytes| {
        if name == "feeds.json" {
            Some(b"{ not json".to_vec())
        } else {
            Some(bytes)
        }
    });
    assert!(matches!(restore_err(bytes), BackupError::Damaged(_)));
}

#[test]
fn encrypted_file_on_plain_path_requires_passphrase() {
    let mut encrypted = Vec::new();
    export_encrypted(&seeded_db(), &mut encrypted, PASSPHRASE).unwrap();
    assert!(matches!(
        restore_err(encrypted),
        BackupError::PassphraseRequired
    ));
}

#[test]
fn wrong_passphrase_is_refused() {
    let mut encrypted = Vec::new();
    export_encrypted(&seeded_db(), &mut encrypted, PASSPHRASE).unwrap();
    let dst = Database::open_in_memory().unwrap();
    let err = restore_encrypted(&dst, Cursor::new(encrypted), b"wrong").unwrap_err();
    assert!(
        matches!(err, BackupError::WrongPassphraseOrDamaged),
        "{err:?}"
    );
    assert!(dst.list_all_content_items().unwrap().is_empty());
}

#[test]
fn tampered_encrypted_backup_is_refused() {
    let mut encrypted = Vec::new();
    export_encrypted(&seeded_db(), &mut encrypted, PASSPHRASE).unwrap();
    let last = encrypted.len() - 1;
    encrypted[last] ^= 0x01;
    let dst = Database::open_in_memory().unwrap();
    let err = restore_encrypted(&dst, Cursor::new(encrypted), PASSPHRASE).unwrap_err();
    assert!(
        matches!(err, BackupError::WrongPassphraseOrDamaged),
        "{err:?}"
    );
}

#[test]
fn stats_count_highlights() {
    let db = seeded_db();
    let mut buf = Cursor::new(Vec::new());
    let exported = export(&db, &mut buf).unwrap();
    assert_eq!(exported.highlights, 2);

    let dst = Database::open_in_memory().unwrap();
    let restored = restore(&dst, Cursor::new(buf.into_inner())).unwrap();
    assert_eq!(restored.highlights, 2);
}
