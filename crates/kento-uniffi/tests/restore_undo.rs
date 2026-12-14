//! One-step undo of a restore (spec US5, D3: B; FR-014, FR-016–FR-019).

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::Arc;

use common::{TempDir, backup_file, dump_records, path_string, seed_file};
use kento_uniffi::{Library, RestoreError};

/// Library A open, with backups of B and C ready.
fn fixture() -> (TempDir, Arc<Library>) {
    let dir = TempDir::new("restore-undo");
    seed_file(&dir.db(), "A");
    for label in ["B", "C"] {
        let src = dir.file(&format!("source-{label}.db"));
        seed_file(&src, label);
        backup_file(&src, &dir.file(&format!("{label}.zip")));
    }
    let lib = Library::open(path_string(&dir.db())).unwrap();
    (dir, lib)
}

fn restore(lib: &Arc<Library>, dir: &TempDir, label: &str, keep: bool) {
    lib.clone()
        .prepare_restore(path_string(&dir.file(&format!("{label}.zip"))), None)
        .unwrap()
        .commit(keep)
        .unwrap();
}

#[test]
fn nothing_to_undo_on_a_fresh_library() {
    let (_dir, lib) = fixture();
    assert!(lib.previous_library().is_none());
    assert!(matches!(
        lib.undo_last_restore(),
        Err(RestoreError::NothingToUndo)
    ));
}

#[test]
fn undo_restores_previous_library() {
    let (dir, lib) = fixture();
    let a = dump_records(&dir.db());
    restore(&lib, &dir, "B", true);
    assert_ne!(dump_records(&dir.db()), a);

    lib.undo_last_restore().unwrap();
    assert_eq!(dump_records(&dir.db()), a);
    assert!(lib.previous_library().is_none(), "undo is offered once");
    assert!(matches!(
        lib.undo_last_restore(),
        Err(RestoreError::NothingToUndo)
    ));
    assert!(!dir.path().join("previous/kento.previous.db").exists());
}

#[test]
fn second_restore_replaces_previous() {
    let (dir, lib) = fixture();
    restore(&lib, &dir, "B", true);
    let b = dump_records(&dir.db());
    restore(&lib, &dir, "C", true);

    lib.undo_last_restore().unwrap();
    assert_eq!(
        dump_records(&dir.db()),
        b,
        "undo goes back to just before C"
    );
}

#[test]
fn remove_previous_ends_undo() {
    let (dir, lib) = fixture();
    restore(&lib, &dir, "B", true);
    assert!(lib.previous_library().is_some());
    lib.remove_previous_library().unwrap();
    assert!(lib.previous_library().is_none());
    assert!(matches!(
        lib.undo_last_restore(),
        Err(RestoreError::NothingToUndo)
    ));
}

#[test]
fn commit_without_previous_keeps_no_copy() {
    let (dir, lib) = fixture();
    restore(&lib, &dir, "B", true);
    // Restoring without undo (no room) also drops the older copy: it would
    // put back a library from before an earlier restore.
    restore(&lib, &dir, "C", false);
    assert!(lib.previous_library().is_none());
    assert!(!dir.path().join("previous/kento.previous.db").exists());
}

#[test]
fn in_memory_library_keeps_no_copy() {
    let dir = TempDir::new("restore-undo-mem");
    let src = dir.file("source.db");
    seed_file(&src, "B");
    backup_file(&src, &dir.file("B.zip"));
    let lib = Library::new();
    lib.clone()
        .prepare_restore(path_string(&dir.file("B.zip")), None)
        .unwrap()
        .commit(true)
        .unwrap();
    assert!(lib.previous_library().is_none());
    assert_eq!(lib.items().len(), 2, "B's post and bookmark");
}

#[test]
fn restore_and_undo_clear_sync_state() {
    let (dir, lib) = fixture();
    let set_sync = || {
        let conn = rusqlite::Connection::open(dir.db()).unwrap();
        conn.execute_batch("UPDATE sync_state SET account_id = 'acct', cursor_seq = 7;")
            .unwrap();
    };
    let sync_account = || -> Option<String> {
        let conn = rusqlite::Connection::open(dir.db()).unwrap();
        conn.query_row("SELECT account_id FROM sync_state", [], |r| r.get(0))
            .unwrap()
    };

    set_sync();
    restore(&lib, &dir, "B", true);
    assert_eq!(sync_account(), None, "restore unenrolls");

    set_sync();
    lib.undo_last_restore().unwrap();
    assert_eq!(
        sync_account(),
        None,
        "undo unenrolls (the kept copy was cleared)"
    );
    assert!(!lib.is_sync_configured());
}

#[test]
fn previous_library_reports_replaced_at_and_size() {
    let (dir, lib) = fixture();
    restore(&lib, &dir, "B", true);
    let info = lib.previous_library().unwrap();
    assert!(info.size_bytes > 0);
    assert!(
        time::OffsetDateTime::parse(
            &info.replaced_at,
            &time::format_description::well_known::Rfc3339
        )
        .is_ok(),
        "{:?}",
        info.replaced_at
    );
    // The live library does not carry the kept-copy marker after an undo.
    lib.undo_last_restore().unwrap();
    let conn = rusqlite::Connection::open(dir.db()).unwrap();
    let (kept, replaced): (Option<String>, Option<String>) = conn
        .query_row(
            "SELECT kept_for_restore, replaced_at FROM local_library_state",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((kept, replaced), (None, None));
}

#[test]
fn undo_survives_reopening_the_library() {
    let (dir, lib) = fixture();
    let a = dump_records(&dir.db());
    restore(&lib, &dir, "B", true);
    drop(lib);
    let lib = Library::open(path_string(&dir.db())).unwrap();
    assert!(lib.previous_library().is_some());
    lib.undo_last_restore().unwrap();
    assert_eq!(dump_records(&dir.db()), a);
}
