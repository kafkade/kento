//! The local-only restore marker (`local_library_state`, migration V17,
//! ADR-035): one row per database, never in backups, never synced.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Cursor, Read};

use kento_storage::Database;
use kento_storage::backup;

#[test]
fn fresh_database_has_empty_state() {
    let db = Database::open_in_memory().unwrap();
    let state = db.local_library_state().unwrap();
    assert_eq!(state.restore_id, None);
    assert_eq!(state.kept_for_restore, None);
    assert_eq!(state.replaced_at, None);
}

#[test]
fn setters_round_trip() {
    let db = Database::open_in_memory().unwrap();
    db.set_restore_id(Some("r-1")).unwrap();
    db.set_kept_for_restore("r-2", "2026-12-14T00:00:00Z")
        .unwrap();
    let state = db.local_library_state().unwrap();
    assert_eq!(state.restore_id.as_deref(), Some("r-1"));
    assert_eq!(state.kept_for_restore.as_deref(), Some("r-2"));
    assert_eq!(state.replaced_at.as_deref(), Some("2026-12-14T00:00:00Z"));

    db.clear_kept_for_restore().unwrap();
    db.set_restore_id(None).unwrap();
    let state = db.local_library_state().unwrap();
    assert_eq!(state.restore_id, None);
    assert_eq!(state.kept_for_restore, None);
    assert_eq!(state.replaced_at, None);
}

#[test]
fn state_is_not_in_backups() {
    let db = Database::open_in_memory().unwrap();
    db.set_restore_id(Some("r-1")).unwrap();
    let mut bytes = Vec::new();
    backup::export(&db, Cursor::new(&mut bytes)).unwrap();

    let mut archive = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).unwrap();
        let name = entry.name().unwrap().to_string();
        assert!(!name.contains("local_library_state"), "{name}");
        let mut text = String::new();
        entry.read_to_string(&mut text).unwrap();
        assert!(!text.contains("r-1"), "restore id leaked into {name}");
    }
}
