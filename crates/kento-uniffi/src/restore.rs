//! Safe restore, undo, and backup across the UniFFI boundary (ADR-035,
//! `specs/001-safe-restore-backup/contracts/uniffi-backup.md`).
//!
//! A restore is two calls: [`Library::prepare_restore`] validates the backup
//! into a staged database without touching the library, and
//! [`PendingRestore::commit`] replaces the library from it in one transaction.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use kento_storage::backup::BackupError;
use kento_storage::restore::{self as core_restore, Staged};

use crate::{BackupSummary, Library};

/// Why a restore, undo, or backup step was refused. Each case has a plain
/// message in the app (spec FR-005). Details never contain library content.
#[derive(Debug, Clone, thiserror::Error, uniffi::Error)]
pub enum RestoreError {
    /// The file is not a kento backup.
    #[error("not a kento backup")]
    NotABackup,
    /// The backup is damaged or incomplete.
    #[error("backup is damaged: {detail}")]
    Damaged {
        /// Technical detail for logs.
        detail: String,
    },
    /// The backup was made by a newer kento.
    #[error("backup version {backup} is newer than supported {supported}")]
    NewerVersion {
        /// Version recorded in the backup.
        backup: i64,
        /// Newest version this build reads.
        supported: i64,
    },
    /// The backup is passphrase-protected and no passphrase was given.
    #[error("backup is passphrase-protected")]
    PassphraseRequired,
    /// The passphrase is wrong, or the protected file was altered.
    #[error("wrong passphrase or damaged backup")]
    WrongPassphraseOrDamaged,
    /// The device ran out of space.
    #[error("not enough free space")]
    InsufficientSpace,
    /// Another restore or undo is in progress.
    #[error("another restore is in progress")]
    Busy,
    /// There is no kept previous library to put back.
    #[error("nothing to undo")]
    NothingToUndo,
    /// Reading or writing a file failed.
    #[error("file error: {detail}")]
    Io {
        /// Technical detail for logs.
        detail: String,
    },
}

impl From<BackupError> for RestoreError {
    fn from(err: BackupError) -> Self {
        match err {
            BackupError::NotABackup => Self::NotABackup,
            BackupError::Damaged(detail) => Self::Damaged { detail },
            BackupError::NewerVersion { backup, supported } => {
                Self::NewerVersion { backup, supported }
            }
            BackupError::PassphraseRequired => Self::PassphraseRequired,
            BackupError::WrongPassphraseOrDamaged => Self::WrongPassphraseOrDamaged,
            BackupError::InsufficientSpace => Self::InsufficientSpace,
            BackupError::Io(detail) => Self::Io { detail },
            BackupError::Storage(e) => Self::Io {
                detail: e.to_string(),
            },
        }
    }
}

impl From<kento_storage::StorageError> for RestoreError {
    fn from(err: kento_storage::StorageError) -> Self {
        BackupError::from(err).into()
    }
}

impl From<std::io::Error> for RestoreError {
    fn from(err: std::io::Error) -> Self {
        BackupError::from(err).into()
    }
}

/// What the reader confirms before a restore replaces the library
/// (data-model.md `RestorePreview`, spec FR-004).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RestorePreview {
    /// When the backup was made (RFC 3339, from its manifest).
    pub created_at: String,
    /// Schema version recorded in the backup.
    pub schema_version: i64,
    /// Whether the backup was passphrase-protected.
    pub encrypted: bool,
    /// Saved items (documents), not counting highlights.
    pub items: u64,
    /// Highlights.
    pub highlights: u64,
    /// Notes.
    pub notes: u64,
    /// Feed subscriptions.
    pub feeds: u64,
    /// Tags.
    pub tags: u64,
    /// Collections.
    pub collections: u64,
    /// Review cards.
    pub review_cards: u64,
    /// Size of the staged database, for the app's free-space check.
    pub staged_bytes: u64,
}

impl RestorePreview {
    fn from_staged(staged: &Staged) -> Self {
        let n = |v: usize| u64::try_from(v).unwrap_or(u64::MAX);
        let s = &staged.stats;
        Self {
            created_at: staged.manifest.created_at.clone(),
            schema_version: staged.manifest.schema_version,
            encrypted: staged.encrypted,
            items: n(s.content_items.saturating_sub(s.highlights)),
            highlights: n(s.highlights),
            notes: n(s.notes),
            feeds: n(s.feeds),
            tags: n(s.tags),
            collections: n(s.collections),
            review_cards: n(s.review_cards),
            staged_bytes: staged.staged_bytes,
        }
    }
}

/// The kept previous library, if one can be put back (data-model.md
/// `PreviousLibrary`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PreviousLibraryInfo {
    /// When it was replaced (RFC 3339).
    pub replaced_at: String,
    /// Its size in bytes.
    pub size_bytes: u64,
}

/// A validated, staged backup waiting for the reader's confirmation.
///
/// Dropping it without [`Self::commit`] is the same as [`Self::cancel`].
#[derive(uniffi::Object)]
pub struct PendingRestore {
    library: Arc<Library>,
    staged: Mutex<Option<Staged>>,
    preview: RestorePreview,
}

impl std::fmt::Debug for PendingRestore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingRestore")
            .field("preview", &self.preview)
            .finish_non_exhaustive()
    }
}

impl Library {
    /// Directory holding the library file, or `None` for an in-memory library.
    fn library_dir(&self) -> Option<PathBuf> {
        self.path
            .as_deref()
            .and_then(std::path::Path::parent)
            .map(std::path::Path::to_path_buf)
    }

    /// Mark a restore or undo as running; `Busy` if one already is.
    fn begin_restore(&self) -> Result<(), RestoreError> {
        let mut busy = self
            .restore_busy
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if *busy {
            return Err(RestoreError::Busy);
        }
        *busy = true;
        Ok(())
    }

    /// Delete a staged restore; for an in-memory library also its temporary
    /// directory.
    fn discard_staged(&self, staged: &Staged) {
        core_restore::remove_db_files(&staged.path);
        if self.library_dir().is_none()
            && let Some(dir) = staged.path.parent()
        {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    fn end_restore(&self) {
        *self
            .restore_busy
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = false;
    }

    /// Drop the in-memory sync session: a restored or undone library is not
    /// enrolled (spec D2).
    fn drop_sync_session(&self) {
        *self.sync.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

impl Drop for PendingRestore {
    fn drop(&mut self) {
        let staged = self
            .staged
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(staged) = staged {
            self.library.discard_staged(&staged);
            self.library.end_restore();
        }
    }
}

#[uniffi::export]
impl Library {
    /// Validates the backup at `path` by restoring it into a staged copy,
    /// without touching this library, and returns it for confirmation.
    ///
    /// A passphrase-protected backup needs `passphrase`; a plain one ignores
    /// it. Only one restore can be pending or running at a time.
    ///
    /// # Errors
    ///
    /// [`RestoreError`] naming why the backup was refused, or `Busy`.
    #[allow(clippy::needless_pass_by_value)] // owned args are the idiomatic UniFFI signature
    pub fn prepare_restore(
        self: Arc<Self>,
        path: String,
        passphrase: Option<String>,
    ) -> Result<Arc<PendingRestore>, RestoreError> {
        self.begin_restore()?;
        let staging_dir = self.library_dir().map_or_else(
            || std::env::temp_dir().join(format!("kento-restore-{}", uuid::Uuid::new_v4())),
            |dir| dir.join(core_restore::STAGING_DIR),
        );
        match core_restore::stage(
            std::path::Path::new(&path),
            &staging_dir,
            passphrase.as_deref().map(str::as_bytes),
        ) {
            Ok(staged) => Ok(Arc::new(PendingRestore {
                preview: RestorePreview::from_staged(&staged),
                staged: Mutex::new(Some(staged)),
                library: self,
            })),
            Err(err) => {
                self.end_restore();
                Err(err.into())
            }
        }
    }

    /// The kept previous library, if the last restore can be undone.
    #[must_use]
    pub fn previous_library(&self) -> Option<PreviousLibraryInfo> {
        let dir = self.library_dir()?;
        let live = self.lock().local_library_state().ok()?.restore_id;
        let (state, size) = core_restore::previous_info(&dir, live.as_deref())?;
        Some(PreviousLibraryInfo {
            replaced_at: state.replaced_at.unwrap_or_default(),
            size_bytes: size,
        })
    }

    /// Puts back the library the last restore replaced, in one transaction,
    /// then deletes the kept copy. The result is not enrolled in sync.
    ///
    /// # Errors
    ///
    /// `NothingToUndo` if no valid copy is kept, `Busy` if a restore is
    /// running, or another [`RestoreError`] (the library is then unchanged).
    pub fn undo_last_restore(&self) -> Result<BackupSummary, RestoreError> {
        let dir = self.library_dir().ok_or(RestoreError::NothingToUndo)?;
        self.begin_restore()?;
        self.feeds.cancel();
        let result = (|| {
            let db = self.lock();
            let live = db.local_library_state()?.restore_id;
            if core_restore::previous_info(&dir, live.as_deref()).is_none() {
                core_restore::remove_previous(&dir);
                return Err(RestoreError::NothingToUndo);
            }
            db.replace_from(&core_restore::previous_path(&dir), "undo")?;
            self.feeds.library_replaced();
            db.clear_kept_for_restore()?;
            core_restore::remove_previous(&dir);
            let stats = kento_storage::backup::stats(&db)?;
            Ok(BackupSummary::from(stats))
        })();
        if result.is_ok() {
            self.drop_sync_session();
        }
        self.end_restore();
        result
    }

    /// Deletes the kept previous library; the last restore can no longer be
    /// undone.
    ///
    /// # Errors
    ///
    /// `Busy` if a restore or undo is running.
    pub fn remove_previous_library(&self) -> Result<(), RestoreError> {
        self.begin_restore()?;
        if let Some(dir) = self.library_dir() {
            core_restore::remove_previous(&dir);
        }
        self.end_restore();
        Ok(())
    }
}

#[uniffi::export]
impl PendingRestore {
    /// What the backup contains, for the confirmation screen.
    #[must_use]
    pub fn preview(&self) -> RestorePreview {
        self.preview.clone()
    }

    /// Replaces the library with the staged backup in one transaction.
    ///
    /// With `keep_previous`, the current library is kept first so the restore
    /// can be undone once (an in-memory library never keeps a copy). The
    /// restored library is not enrolled in sync.
    ///
    /// # Errors
    ///
    /// `Busy` after an earlier commit or cancel; `InsufficientSpace` or
    /// another [`RestoreError`] if the replace fails, leaving the library
    /// unchanged.
    pub fn commit(&self, keep_previous: bool) -> Result<BackupSummary, RestoreError> {
        let staged = self
            .staged
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .ok_or(RestoreError::Busy)?;
        let library = &self.library;
        let keep_dir = if keep_previous {
            library.library_dir()
        } else {
            None
        };

        library.feeds.cancel();
        let result = (|| {
            let db = library.lock();
            if let Some(dir) = &keep_dir {
                core_restore::make_previous(&db, dir, &staged.restore_id)?;
            }
            if let Err(err) = db.replace_from(&staged.path, "replace") {
                if let Some(dir) = &keep_dir {
                    core_restore::remove_previous_pending(dir);
                }
                return Err(err.into());
            }
            library.feeds.library_replaced();
            match (&keep_dir, library.library_dir()) {
                // A failed rename is retried by recovery on the next open.
                (Some(dir), _) => drop(core_restore::promote_previous(dir)),
                // The old copy belongs to an earlier restore: it is stale now.
                (None, Some(dir)) => core_restore::remove_previous(&dir),
                (None, None) => {}
            }
            Ok(BackupSummary::from(staged.stats))
        })();

        library.discard_staged(&staged);
        if result.is_ok() {
            library.drop_sync_session();
        }
        library.end_restore();
        result
    }

    /// Discards the staged backup. Safe to call more than once.
    pub fn cancel(&self) {
        let staged = self
            .staged
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(staged) = staged {
            self.library.discard_staged(&staged);
            self.library.end_restore();
        }
    }
}
