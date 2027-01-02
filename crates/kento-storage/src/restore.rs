//! Safe library restore and one-step undo (ADR-035, spec 001).
//!
//! A restore is staged first: the backup is written into a fresh database
//! file, so every check runs before the live library is touched. Confirming it
//! replaces the live library from the staged copy in one `SQLite` transaction
//! ([`Database::replace_from`]), so termination at any point leaves either the
//! original or the complete result. Before the replace, a compact copy of the
//! live library can be kept for one undo. A local marker table
//! (`local_library_state`) records which restore produced a library, and
//! [`recover`] uses it on open to decide which leftover files to keep.

/// Tables a restore or undo replaces as a whole, in the live library.
///
/// Sync bookkeeping is included: the source always has empty sync tables
/// (a fresh staged database, or a kept copy whose sync tables were cleared), so
/// replacing them leaves the library unenrolled (spec D2). `content_items_fts`
/// is the FTS5 table; its shadow tables follow it.
pub const REPLACED_TABLES: &[&str] = &[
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
    "link_health",
    "import_log",
    "extraction_log",
    "settings",
    "sync_state",
    "sync_outbox",
    "sync_local_seq",
    "sync_entity_clock",
    "sync_set_edge",
    "sync_tombstones",
    "sync_applied",
    "sync_conflicts",
    "remote_account_binding",
    "web_sync_setup",
    "web_sync_runtime",
    "local_library_state",
];

/// Tables a restore never touches: the migration history, which must match
/// the build that opened the file.
pub const NEVER_TOUCHED: &[&str] = &["__schema_migrations"];

/// Sync bookkeeping tables, cleared in a kept previous copy (spec D2). The
/// single-row tables are reset to their migration defaults rather than emptied.
pub(crate) const SYNC_TABLES: &[&str] = &[
    "sync_outbox",
    "sync_entity_clock",
    "sync_set_edge",
    "sync_tombstones",
    "sync_applied",
    "sync_conflicts",
    "remote_account_binding",
    "web_sync_setup",
];

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::backup::{self, BackupError, BackupManifest, BackupStats};
use crate::db::Database;
use crate::fault;

/// Directory next to the library that holds a staged restore.
pub const STAGING_DIR: &str = "restore-staging";
/// Directory next to the library that holds the kept previous library.
pub const PREVIOUS_DIR: &str = "previous";
/// File name of a staged restore inside [`STAGING_DIR`].
const STAGED_FILE: &str = "kento.restore.db";

/// A backup validated and written into a staged database, waiting to be
/// committed (data-model.md `PendingRestore`).
#[derive(Debug, Clone)]
pub struct Staged {
    /// The staged database file.
    pub path: PathBuf,
    /// The new restore id carried into the library on commit.
    pub restore_id: String,
    /// Record counts of the backup.
    pub stats: BackupStats,
    /// The backup's manifest (creation time, schema version).
    pub manifest: BackupManifest,
    /// Whether the backup was passphrase-protected.
    pub encrypted: bool,
    /// Size of the staged database in bytes.
    pub staged_bytes: u64,
}

/// Validate `archive` by restoring it into a fresh staged database inside
/// `staging_dir`, without touching the live library.
///
/// A passphrase-protected archive needs `passphrase`; a plain archive ignores
/// it. Any earlier staged file is replaced. On error nothing is left behind.
///
/// # Errors
///
/// Returns the [`BackupError`] that explains why the archive was refused.
pub fn stage(
    archive: &Path,
    staging_dir: &Path,
    passphrase: Option<&[u8]>,
) -> Result<Staged, BackupError> {
    std::fs::create_dir_all(staging_dir)?;
    let path = staging_dir.join(STAGED_FILE);
    remove_db_files(&path);

    let result = stage_into(archive, &path, passphrase);
    if result.is_err() {
        remove_db_files(&path);
    }
    result
}

fn stage_into(
    archive: &Path,
    path: &Path,
    passphrase: Option<&[u8]>,
) -> Result<Staged, BackupError> {
    let mut file = File::open(archive)?;
    let mut prefix = [0u8; backup::ENCRYPTED_MAGIC.len()];
    let read = file.read(&mut prefix)?;
    let encrypted = backup::is_encrypted_backup(&prefix[..read]);
    drop(file);

    let db = Database::open(path)?;
    let reader = BufReader::new(File::open(archive)?);
    let (stats, manifest) = match (encrypted, passphrase) {
        (true, None) => return Err(BackupError::PassphraseRequired),
        (true, Some(pass)) => backup::restore_encrypted_with_manifest(&db, reader, pass)?,
        (false, _) => backup::restore_with_manifest(&db, reader)?,
    };
    let restore_id = Uuid::new_v4().to_string();
    db.set_restore_id(Some(&restore_id))?;
    // Closing the last connection checkpoints the WAL into the main file.
    drop(db);
    let staged_bytes = std::fs::metadata(path)?.len();

    fault::hit("stage:done");
    Ok(Staged {
        path: path.to_owned(),
        restore_id,
        stats,
        manifest,
        encrypted,
        staged_bytes,
    })
}

/// Delete a database file and its WAL sidecars, ignoring missing files.
pub fn remove_db_files(path: &Path) {
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut p = path.as_os_str().to_owned();
        p.push(suffix);
        let _ = std::fs::remove_file(PathBuf::from(p));
    }
}

/// File name of the kept previous library inside [`PREVIOUS_DIR`].
pub const PREVIOUS_FILE: &str = "kento.previous.db";
/// File name of a previous copy still being made (promoted after commit).
const PENDING_FILE: &str = "kento.previous.pending.db";

/// Path of the kept previous library for the library in `db_dir`.
#[must_use]
pub fn previous_path(db_dir: &Path) -> PathBuf {
    db_dir.join(PREVIOUS_DIR).join(PREVIOUS_FILE)
}

fn pending_path(db_dir: &Path) -> PathBuf {
    db_dir.join(PREVIOUS_DIR).join(PENDING_FILE)
}

/// Copy the live library `db` to the pending previous copy, before a restore.
///
/// This is data-model.md `PreviousLibrary`: the copy's sync tables are
/// cleared (spec D2), and it records the restore it is kept for and when.
///
/// The copy only becomes the previous library through [`promote_previous`]
/// after the restore commits; [`recover`] discards it otherwise.
///
/// # Errors
///
/// Returns [`BackupError::InsufficientSpace`] if the copy doesn't fit, or
/// another [`BackupError`]; nothing is left behind on error.
pub fn make_previous(db: &Database, db_dir: &Path, restore_id: &str) -> Result<(), BackupError> {
    let dir = db_dir.join(PREVIOUS_DIR);
    std::fs::create_dir_all(&dir)?;
    let pending = pending_path(db_dir);
    remove_db_files(&pending);

    let result = (|| -> Result<(), BackupError> {
        db.vacuum_into(&pending)?;
        let copy = Database::open(&pending)?;
        copy.clear_sync_state()?;
        let replaced_at = time::OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default();
        copy.set_kept_for_restore(restore_id, &replaced_at)?;
        Ok(())
    })();
    if result.is_err() {
        remove_db_files(&pending);
        return result;
    }
    fault::hit("previous:after-copy");
    Ok(())
}

/// Make the pending copy the previous library, replacing any older one.
///
/// # Errors
///
/// Returns [`BackupError::Io`] if the rename fails; [`recover`] retries it on
/// the next open.
pub fn promote_previous(db_dir: &Path) -> Result<(), BackupError> {
    let pending = pending_path(db_dir);
    let previous = previous_path(db_dir);
    remove_db_files(&previous);
    std::fs::rename(&pending, &previous)?;
    remove_db_files(&pending);
    Ok(())
}

/// Delete a pending previous copy (a restore that didn't commit).
pub fn remove_previous_pending(db_dir: &Path) {
    remove_db_files(&pending_path(db_dir));
}

/// Delete the kept previous library and any pending copy.
pub fn remove_previous(db_dir: &Path) {
    remove_db_files(&pending_path(db_dir));
    remove_db_files(&previous_path(db_dir));
}

/// The kept previous library's marker and file size, if it is valid for the
/// live library whose restore id is `live_restore_id` (its
/// `kept_for_restore` matches). `None` if there is none or it is stale.
#[must_use]
pub fn previous_info(
    db_dir: &Path,
    live_restore_id: Option<&str>,
) -> Option<(crate::LocalLibraryState, u64)> {
    let path = previous_path(db_dir);
    if !path.exists() {
        return None;
    }
    let state = kept_marker(&path)?;
    if live_restore_id.is_none() || state.kept_for_restore.as_deref() != live_restore_id {
        return None;
    }
    let size = std::fs::metadata(&path).ok()?.len();
    Some((state, size))
}

/// Read a kept copy's marker, migrating it to this build's schema first. A
/// copy that can't be opened (for example a partial write) yields `None`.
fn kept_marker(path: &Path) -> Option<crate::LocalLibraryState> {
    let copy = Database::open(path).ok()?;
    copy.local_library_state().ok()
}

/// Clean up after an interrupted or unconfirmed restore, before the library
/// in `db_dir` is opened (data-model.md "Recovery on open").
///
/// Staged restores are always discarded: a staged file is only committed while
/// the app is running, so one found on open was never confirmed, or its commit
/// was interrupted and rolled back.
pub fn recover(db_dir: &Path) {
    // Empty the directory but keep it: the app marks it excluded from device
    // backup, and that mark lives on the directory itself.
    let Ok(entries) = std::fs::read_dir(db_dir.join(STAGING_DIR)) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let _ = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
    }
}

/// Settle the kept previous library against the live library's
/// `restore_id`, after the library is opened and before it is used
/// (data-model.md "Recovery on open").
///
/// - A pending copy kept for the live restore is promoted (the commit
///   happened); any other pending copy is deleted (it didn't).
/// - A previous copy not kept for the live restore is deleted (it is stale, or
///   an undo of it committed).
pub fn recover_previous(db_dir: &Path, live_restore_id: Option<&str>) {
    let pending = pending_path(db_dir);
    if pending.exists() {
        let matches = live_restore_id.is_some()
            && kept_marker(&pending)
                .is_some_and(|s| s.kept_for_restore.as_deref() == live_restore_id);
        if matches {
            let _ = promote_previous(db_dir);
        } else {
            remove_db_files(&pending);
        }
    }
    if previous_path(db_dir).exists() && previous_info(db_dir, live_restore_id).is_none() {
        remove_db_files(&previous_path(db_dir));
    }
}
