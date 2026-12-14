//! Restore safety (spec US1, US2, US3; contracts/uniffi-backup.md): a restore is
//! validated before the library is touched, refusals change nothing, and a
//! committed restore reproduces the backup.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::Arc;

use common::{
    PASSPHRASE, TempDir, backup_file, bad_archives, dump, dump_records, path_string, seed_file,
    staging_files,
};
use kento_uniffi::{Library, RestoreError};

/// Library A (open) and a backup of a different library B.
struct Fixture {
    dir: TempDir,
    lib: Arc<Library>,
    archive: std::path::PathBuf,
    source_db: std::path::PathBuf,
}

fn fixture() -> Fixture {
    let dir = TempDir::new("restore-safety");
    seed_file(&dir.db(), "A");
    let source_db = dir.file("source-b.db");
    seed_file(&source_db, "B");
    let archive = dir.file("b.zip");
    backup_file(&source_db, &archive);
    let lib = Library::open(path_string(&dir.db())).unwrap();
    Fixture {
        dir,
        lib,
        archive,
        source_db,
    }
}

#[test]
fn prepare_does_not_touch_library_then_cancel() {
    let f = fixture();
    let before = dump(&f.dir.db());

    let pending = f
        .lib
        .clone()
        .prepare_restore(path_string(&f.archive), None)
        .unwrap();
    assert_eq!(dump(&f.dir.db()), before, "prepare changed the library");
    assert_eq!(staging_files(f.dir.path()).len(), 1, "staged file expected");

    pending.cancel();
    assert_eq!(dump(&f.dir.db()), before, "cancel changed the library");
    assert!(staging_files(f.dir.path()).is_empty(), "cancel left files");
}

#[test]
fn prepare_does_not_touch_library_then_drop() {
    let f = fixture();
    let before = dump(&f.dir.db());
    let pending = f
        .lib
        .clone()
        .prepare_restore(path_string(&f.archive), None)
        .unwrap();
    drop(pending);
    assert_eq!(dump(&f.dir.db()), before);
    assert!(staging_files(f.dir.path()).is_empty());
    // Not busy any more.
    f.lib
        .clone()
        .prepare_restore(path_string(&f.archive), None)
        .unwrap()
        .cancel();
}

#[test]
fn refusals_leave_library_unchanged() {
    let f = fixture();
    let before = dump(&f.dir.db());
    for (label, path) in bad_archives(&f.archive, f.dir.path()) {
        let err = f
            .lib
            .clone()
            .prepare_restore(path_string(&path), None)
            .expect_err(label);
        let ok = match label {
            "not_a_backup" | "foreign_zip" => matches!(err, RestoreError::NotABackup),
            "truncated" | "missing_entry" => matches!(err, RestoreError::Damaged { .. }),
            "newer" => matches!(err, RestoreError::NewerVersion { .. }),
            _ => unreachable!(),
        };
        assert!(ok, "{label}: unexpected {err:?}");
        assert_eq!(dump(&f.dir.db()), before, "{label} changed the library");
        assert!(staging_files(f.dir.path()).is_empty(), "{label} left files");
    }
    // A refusal never leaves the library busy.
    f.lib
        .clone()
        .prepare_restore(path_string(&f.archive), None)
        .unwrap()
        .cancel();
}

#[test]
fn missing_file_is_an_io_error() {
    let f = fixture();
    let err = f
        .lib
        .clone()
        .prepare_restore(path_string(&f.dir.file("nope.zip")), None)
        .unwrap_err();
    assert!(matches!(err, RestoreError::Io { .. }), "{err:?}");
}

#[test]
fn preview_counts_match_archive() {
    let f = fixture();
    let pending = f
        .lib
        .clone()
        .prepare_restore(path_string(&f.archive), None)
        .unwrap();
    let p = pending.preview();
    assert_eq!(p.items, 2, "post and bookmark");
    assert_eq!(p.highlights, 1);
    assert_eq!(p.notes, 1);
    assert_eq!(p.feeds, 1);
    assert_eq!(p.tags, 1);
    assert_eq!(p.collections, 2);
    assert_eq!(p.review_cards, 1);
    assert!(!p.encrypted);
    assert_eq!(p.schema_version, 17);
    assert!(
        time::OffsetDateTime::parse(
            &p.created_at,
            &time::format_description::well_known::Rfc3339
        )
        .is_ok(),
        "created_at {:?}",
        p.created_at
    );
    assert!(p.staged_bytes > 0);
}

#[test]
fn second_prepare_is_busy() {
    let f = fixture();
    let first = f
        .lib
        .clone()
        .prepare_restore(path_string(&f.archive), None)
        .unwrap();
    let err = f
        .lib
        .clone()
        .prepare_restore(path_string(&f.archive), None)
        .unwrap_err();
    assert!(matches!(err, RestoreError::Busy), "{err:?}");
    first.cancel();
    assert!(matches!(first.commit(false), Err(RestoreError::Busy)));
}

#[test]
fn committed_restore_equals_backup() {
    let f = fixture();
    let pending = f
        .lib
        .clone()
        .prepare_restore(path_string(&f.archive), None)
        .unwrap();
    let summary = pending.commit(false).unwrap();
    assert_eq!(summary.highlights, 1);
    assert_eq!(dump_records(&f.dir.db()), dump_records(&f.source_db));
    assert!(staging_files(f.dir.path()).is_empty());
    assert!(matches!(pending.commit(false), Err(RestoreError::Busy)));

    // The library object keeps working on the restored contents.
    let titles: Vec<String> = f.lib.inbox().into_iter().map(|i| i.title).collect();
    assert!(titles.iter().any(|t| t == "B post"), "{titles:?}");
    assert!(!titles.iter().any(|t| t == "A post"), "{titles:?}");
}

#[test]
fn restore_clears_sync_state() {
    let f = fixture();
    {
        let conn = rusqlite::Connection::open(f.dir.db()).unwrap();
        conn.execute_batch(
            "UPDATE sync_state SET account_id = 'acct', device_id = 'dev', cursor_seq = 42;",
        )
        .unwrap();
    }
    f.lib
        .clone()
        .prepare_restore(path_string(&f.archive), None)
        .unwrap()
        .commit(false)
        .unwrap();

    let conn = rusqlite::Connection::open(f.dir.db()).unwrap();
    let (account, cursor): (Option<String>, i64) = conn
        .query_row("SELECT account_id, cursor_seq FROM sync_state", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(account, None);
    assert_eq!(cursor, 0);
    let outbox: i64 = conn
        .query_row("SELECT COUNT(*) FROM sync_outbox", [], |r| r.get(0))
        .unwrap();
    assert_eq!(outbox, 0);
    assert!(!f.lib.is_sync_configured());
}

#[test]
fn protected_backup_requires_passphrase() {
    let f = fixture();
    let protected = f.dir.file("b-protected.kento");
    common::protected_backup_file(&f.source_db, &protected);

    let err = f
        .lib
        .clone()
        .prepare_restore(path_string(&protected), None)
        .unwrap_err();
    assert!(matches!(err, RestoreError::PassphraseRequired), "{err:?}");

    let pending = f
        .lib
        .clone()
        .prepare_restore(path_string(&protected), Some(PASSPHRASE.to_owned()))
        .unwrap();
    assert!(pending.preview().encrypted);
    pending.commit(false).unwrap();
    assert_eq!(dump_records(&f.dir.db()), dump_records(&f.source_db));
}

#[test]
fn protected_backup_wrong_passphrase_refused() {
    let f = fixture();
    let protected = f.dir.file("b-protected.kento");
    common::protected_backup_file(&f.source_db, &protected);
    let before = dump(&f.dir.db());

    let err = f
        .lib
        .clone()
        .prepare_restore(path_string(&protected), Some("wrong".to_owned()))
        .unwrap_err();
    assert!(
        matches!(err, RestoreError::WrongPassphraseOrDamaged),
        "{err:?}"
    );
    assert_eq!(dump(&f.dir.db()), before);
    assert!(staging_files(f.dir.path()).is_empty());
}

#[test]
fn restores_every_record_kind() {
    // A clean device: an empty, never-used library restores everything.
    let dir = TempDir::new("restore-clean");
    let source_db = dir.file("source.db");
    seed_file(&source_db, "S");
    let archive = dir.file("s.zip");
    backup_file(&source_db, &archive);

    let fresh = dir.file("fresh").join("kento.db");
    std::fs::create_dir_all(fresh.parent().unwrap()).unwrap();
    // Library::open seeds demo content into an empty database until #247;
    // the restore replaces it either way.
    let lib = Library::open(path_string(&fresh)).unwrap();

    lib.prepare_restore(path_string(&archive), None)
        .unwrap()
        .commit(false)
        .unwrap();
    let restored = dump_records(&fresh);
    let source = dump_records(&source_db);
    for (table, rows) in &source {
        assert!(!rows.is_empty(), "fixture has no {table} rows");
        assert_eq!(restored.get(table), Some(rows), "{table} differs");
    }
}

#[test]
fn failed_export_leaves_no_file() {
    let f = fixture();
    let target = f.dir.file("no-such-dir").join("backup.zip");
    let err = f.lib.export_backup(path_string(&target), None);
    assert!(err.is_err());
    assert!(!target.exists());
    let mut partial = target.into_os_string();
    partial.push(".partial");
    assert!(!std::path::PathBuf::from(partial).exists());
}

#[test]
fn export_is_atomic_and_protectable() {
    let f = fixture();
    let plain = f.dir.file("plain.zip");
    let summary = f.lib.export_backup(path_string(&plain), None).unwrap();
    assert_eq!(summary.highlights, 1);
    assert!(plain.exists());
    assert!(!f.dir.file("plain.zip.partial").exists());

    let protected = f.dir.file("protected.kentobackup");
    f.lib
        .export_backup(path_string(&protected), Some(PASSPHRASE.to_owned()))
        .unwrap();
    let bytes = std::fs::read(&protected).unwrap();
    assert!(kento_storage::is_encrypted_backup(&bytes));

    // Both restore back to the same records.
    let before = dump_records(&f.dir.db());
    for (path, pass) in [(plain, None), (protected, Some(PASSPHRASE.to_owned()))] {
        f.lib
            .clone()
            .prepare_restore(path_string(&path), pass)
            .unwrap()
            .commit(false)
            .unwrap();
        assert_eq!(dump_records(&f.dir.db()), before);
    }
}

#[test]
fn recovery_keeps_the_staging_directory() {
    // The app excludes `restore-staging/` from device backup; recovery must
    // empty it, not delete it (and lose the exclusion).
    let dir = TempDir::new("restore-staging-dir");
    seed_file(&dir.db(), "A");
    let staging = dir.path().join("restore-staging");
    std::fs::create_dir_all(&staging).unwrap();
    std::fs::write(staging.join("kento.restore.db"), b"left over").unwrap();
    drop(Library::open(path_string(&dir.db())).unwrap());
    assert!(staging.is_dir(), "staging directory removed");
    assert!(staging_files(dir.path()).is_empty(), "leftover kept");
}
