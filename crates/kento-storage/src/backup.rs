//! Canonical backup archive format (ZIP of JSON), shared by every client.
//!
//! A kento backup is a ZIP archive whose entries are pretty-printed JSON
//! snapshots of each table in the library, plus a `manifest.json` describing the
//! app and schema version. Keeping the read/write logic here — rather than in
//! any single client — is what makes the format *canonical*: the CLI, the web
//! server, and the iOS app all round-trip the exact same bytes, so a backup
//! produced on one restores on another (issue #118, ADR-020 §4).
//!
//! # Security: the base archive is plaintext and excludes key material
//!
//! The archive produced by [`export`] is an **unencrypted** ZIP of JSON. Anyone
//! who can read the file can read your entire library, so store it somewhere you
//! trust (full-disk encryption, an encrypted volume, a private location).
//!
//! It also deliberately contains **no key material** — not the Account Root Key
//! (ARK), not any device key, not the recovery blob. Those secrets live only in
//! the OS keychain / encrypted key file (see `kento-keystore`), never in a
//! backup. As a result a plaintext archive **cannot on its own restore an
//! encrypted / sync-enabled account**: it round-trips content, but the keys that
//! decrypt synced history must be recovered separately.
//!
//! Two optional, opt-in mechanisms close that gap:
//!
//! - [`export_encrypted`] / [`restore_encrypted`] wrap the same canonical ZIP in
//!   a passphrase-protected container (Argon2id + XChaCha20-Poly1305), so the
//!   archive itself is safe at rest. [`is_encrypted_backup`] lets a restorer
//!   auto-detect which form a file is.
//! - A **key package** (`kento_crypto::KeyPackage`, exported by the CLI's
//!   `device-key export-package`) wraps the ARK so a full recovery is possible
//!   from a client alone. That, not the content archive, is what carries the
//!   keys.
//!
//! The archive layout is:
//!
//! ```text
//! manifest.json          { app, schema_version, created_at }
//! feed_folders.json      [FeedFolder]
//! feeds.json             [Feed]
//! content_items.json     [ContentItem]
//! tags.json              [Tag]
//! collections.json       [Collection]
//! feed_item_meta.json    [FeedItemMeta]
//! bookmark_meta.json     [BookmarkMeta]
//! highlight_meta.json    [HighlightMeta]
//! notes.json             [Note]
//! review_cards.json      [ReviewCard]
//! review_logs.json       [ReviewLog]
//! content_rules.json     [ContentRule]
//! content_item_tags.json      [(content_item_id, tag_id)]
//! collection_items.json       [(content_item_id, collection_id, sort_order)]
//! feed_skipped_entries.json   [(feed_id, entry_key)]  (schema 18+; optional on read)
//! ```
//!
//! `feeds.json` holds every feed row, including unsubscribed ones, so items
//! kept after unsubscribing keep their source label.
//!
//! # Encrypted container format
//!
//! [`export_encrypted`] first builds the canonical ZIP above in memory, then
//! wraps it in a self-describing container:
//!
//! ```text
//! MAGIC(8) = b"KNTBAK\x01\x00"
//! version:u8 = 1
//! salt:[u8;16]                                    Argon2id salt
//! aead_seal(argon2id_kek(passphrase, salt), AAD, zip_bytes)
//!   where AAD = b"kento/v1/backup-archive"
//!   and aead_seal output = nonce(24) ‖ ciphertext ‖ tag(16)
//! ```
//!
//! The magic is a fixed identifier (its trailing `\x01\x00` are part of the
//! identifier, not the version); the `version` byte governs the container
//! layout so it can evolve. Because the ZIP inside is the *same* canonical
//! archive, the encrypted form stays shareable across the CLI, web, and iOS.

use std::io::{Cursor, Read, Seek, SeekFrom, Write};

use kento_core::model::{
    BookmarkMeta, Collection, ContentItem, Feed, FeedFolder, FeedItemMeta, HighlightMeta, Note,
    ReviewCard, ReviewLog, Tag,
};
use kento_core::rule::ContentRule;
use kento_crypto::CryptoError;
use kento_crypto::primitives;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::db::Database;
use crate::error::StorageError;

/// The `app` value every kento backup manifest carries.
pub const MANIFEST_APP: &str = "kento";

/// Why a backup could not be written or restored. Each case is a distinct,
/// user-explainable reason (spec FR-005); clients map them to plain messages.
#[derive(Debug, thiserror::Error)]
pub enum BackupError {
    /// The file is not a kento backup (not an archive, or no kento manifest).
    #[error("not a kento backup")]
    NotABackup,
    /// The file looks like a kento backup but is damaged or incomplete.
    #[error("backup is damaged: {0}")]
    Damaged(String),
    /// The backup was made by a newer kento than this build supports.
    #[error("backup version {backup} is newer than supported {supported} — upgrade kento first")]
    NewerVersion {
        /// Version recorded in the backup.
        backup: i64,
        /// Newest version this build reads.
        supported: i64,
    },
    /// The backup is passphrase-protected and no passphrase was given.
    #[error("backup is passphrase-protected")]
    PassphraseRequired,
    /// Decryption failed: the passphrase is wrong or the file was altered.
    #[error("wrong passphrase or corrupt archive")]
    WrongPassphraseOrDamaged,
    /// The disk or database ran out of space.
    #[error("not enough free space")]
    InsufficientSpace,
    /// Reading or writing the backup file failed.
    #[error("backup file error: {0}")]
    Io(String),
    /// Reading the library failed.
    #[error(transparent)]
    Storage(StorageError),
}

impl From<StorageError> for BackupError {
    fn from(err: StorageError) -> Self {
        match &err {
            StorageError::Sqlite(e) if is_sqlite_full(e) => Self::InsufficientSpace,
            _ => Self::Storage(err),
        }
    }
}

impl From<rusqlite::Error> for BackupError {
    fn from(err: rusqlite::Error) -> Self {
        StorageError::from(err).into()
    }
}

impl From<std::io::Error> for BackupError {
    fn from(err: std::io::Error) -> Self {
        if err.kind() == std::io::ErrorKind::StorageFull {
            Self::InsufficientSpace
        } else {
            Self::Io(err.to_string())
        }
    }
}

impl From<BackupError> for StorageError {
    fn from(err: BackupError) -> Self {
        match err {
            BackupError::Storage(inner) => inner,
            other => Self::Generic(other.to_string()),
        }
    }
}

/// `true` if `err` is `SQLITE_FULL` (disk or `max_page_count` exhausted).
pub(crate) fn is_sqlite_full(err: &rusqlite::Error) -> bool {
    matches!(err, rusqlite::Error::SqliteFailure(e, _) if e.code == rusqlite::ErrorCode::DiskFull)
}

/// Classify a failure while inserting an archive's rows: a full disk, an
/// archive whose rows contradict each other (constraint failure), or other.
fn insert_error(err: StorageError) -> BackupError {
    match &err {
        StorageError::Sqlite(e) if is_sqlite_full(e) => BackupError::InsufficientSpace,
        StorageError::Sqlite(rusqlite::Error::SqliteFailure(e, _))
            if e.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            BackupError::Damaged(format!("inconsistent records: {err}"))
        }
        _ => BackupError::Storage(err),
    }
}

/// Map a ZIP library error: I/O failures keep their kind, anything else is
/// reported through `wrap`.
fn zip_error(err: zip::result::ZipError, wrap: impl FnOnce(String) -> BackupError) -> BackupError {
    match err {
        zip::result::ZipError::Io(io) => io.into(),
        other => wrap(other.to_string()),
    }
}

/// Manifest embedded in every backup archive.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupManifest {
    /// Application name (always [`MANIFEST_APP`]).
    pub app: String,
    /// Schema version at the time of the backup.
    pub schema_version: i64,
    /// RFC-3339 timestamp of when the backup was created.
    pub created_at: String,
}

/// Record counts for a completed export or restore, for user-facing summaries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BackupStats {
    /// Number of feeds.
    pub feeds: usize,
    /// Number of content items.
    pub content_items: usize,
    /// Number of highlights (a subset of `content_items`).
    pub highlights: usize,
    /// Number of tags.
    pub tags: usize,
    /// Number of collections.
    pub collections: usize,
    /// Number of notes.
    pub notes: usize,
    /// Number of review cards.
    pub review_cards: usize,
    /// Number of content rules.
    pub rules: usize,
    /// Total records written or read across every table.
    pub total: usize,
}

/// Names of the JSON entries, in deterministic write order.
mod entry {
    pub const MANIFEST: &str = "manifest.json";
    pub const FEED_FOLDERS: &str = "feed_folders.json";
    pub const FEEDS: &str = "feeds.json";
    pub const CONTENT_ITEMS: &str = "content_items.json";
    pub const TAGS: &str = "tags.json";
    pub const COLLECTIONS: &str = "collections.json";
    pub const FEED_ITEM_META: &str = "feed_item_meta.json";
    pub const BOOKMARK_META: &str = "bookmark_meta.json";
    pub const HIGHLIGHT_META: &str = "highlight_meta.json";
    pub const NOTES: &str = "notes.json";
    pub const REVIEW_CARDS: &str = "review_cards.json";
    pub const REVIEW_LOGS: &str = "review_logs.json";
    pub const CONTENT_RULES: &str = "content_rules.json";
    pub const CONTENT_ITEM_TAGS: &str = "content_item_tags.json";
    pub const COLLECTION_ITEMS: &str = "collection_items.json";
    pub const FEED_SKIPPED_ENTRIES: &str = "feed_skipped_entries.json";
}

/// Write a full backup of `db` to `writer` as a canonical ZIP archive.
///
/// `writer` must be seekable (a file or an in-memory cursor). Returns the record
/// counts for a user-facing summary.
///
/// # Errors
///
/// Returns [`BackupError`] if any table cannot be read or the archive cannot be
/// written.
pub fn export<W: Write + Seek>(db: &Database, writer: W) -> Result<BackupStats, BackupError> {
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    let mut zip = ZipWriter::new(writer);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    let feed_folders = db.list_feed_folders()?;
    let feeds = db.list_all_feeds()?;
    let content_items = db.list_all_content_items()?;
    let tags = db.list_tags()?;
    let collections = db.list_collections()?;
    let feed_item_meta = db.list_all_feed_item_meta()?;
    let bookmark_meta = db.list_all_bookmark_meta()?;
    let highlight_meta = db.list_all_highlight_meta()?;
    let notes = db.list_all_notes()?;
    let review_cards = db.list_all_review_cards()?;
    let review_logs = db.list_all_review_logs()?;
    let rules = db.list_rules()?;
    let content_item_tags = db.list_all_content_item_tags()?;
    let collection_items = db.list_all_collection_items()?;
    let feed_skipped_entries = db.list_all_feed_skipped_entries()?;

    let manifest = BackupManifest {
        app: MANIFEST_APP.to_owned(),
        schema_version: db.schema_version()?,
        created_at: OffsetDateTime::now_utc()
            .format(&Rfc3339)
            .unwrap_or_default(),
    };

    write_entry(&mut zip, &opts, entry::MANIFEST, &manifest)?;
    write_entry(&mut zip, &opts, entry::FEED_FOLDERS, &feed_folders)?;
    write_entry(&mut zip, &opts, entry::FEEDS, &feeds)?;
    write_entry(&mut zip, &opts, entry::CONTENT_ITEMS, &content_items)?;
    write_entry(&mut zip, &opts, entry::TAGS, &tags)?;
    write_entry(&mut zip, &opts, entry::COLLECTIONS, &collections)?;
    write_entry(&mut zip, &opts, entry::FEED_ITEM_META, &feed_item_meta)?;
    write_entry(&mut zip, &opts, entry::BOOKMARK_META, &bookmark_meta)?;
    write_entry(&mut zip, &opts, entry::HIGHLIGHT_META, &highlight_meta)?;
    write_entry(&mut zip, &opts, entry::NOTES, &notes)?;
    write_entry(&mut zip, &opts, entry::REVIEW_CARDS, &review_cards)?;
    write_entry(&mut zip, &opts, entry::REVIEW_LOGS, &review_logs)?;
    write_entry(&mut zip, &opts, entry::CONTENT_RULES, &rules)?;
    write_entry(
        &mut zip,
        &opts,
        entry::CONTENT_ITEM_TAGS,
        &content_item_tags,
    )?;
    write_entry(&mut zip, &opts, entry::COLLECTION_ITEMS, &collection_items)?;
    write_entry(
        &mut zip,
        &opts,
        entry::FEED_SKIPPED_ENTRIES,
        &feed_skipped_entries,
    )?;

    zip.finish().map_err(|e| {
        zip_error(e, |m| {
            BackupError::Io(format!("failed to finalize archive: {m}"))
        })
    })?;

    let total = feed_folders.len()
        + feeds.len()
        + content_items.len()
        + tags.len()
        + collections.len()
        + feed_item_meta.len()
        + bookmark_meta.len()
        + highlight_meta.len()
        + notes.len()
        + review_cards.len()
        + review_logs.len()
        + rules.len()
        + content_item_tags.len()
        + collection_items.len()
        + feed_skipped_entries.len();

    Ok(BackupStats {
        feeds: feeds.len(),
        content_items: content_items.len(),
        highlights: highlight_meta.len(),
        tags: tags.len(),
        collections: collections.len(),
        notes: notes.len(),
        review_cards: review_cards.len(),
        rules: rules.len(),
        total,
    })
}

/// Record counts of the library in `db`, as a backup of it would report.
///
/// # Errors
///
/// Returns [`StorageError`] if a table cannot be read.
pub fn stats(db: &Database) -> Result<BackupStats, StorageError> {
    let feed_folders = db.list_feed_folders()?.len();
    let feeds = db.list_all_feeds()?.len();
    let content_items = db.list_all_content_items()?.len();
    let highlights = db.list_all_highlight_meta()?.len();
    let tags = db.list_tags()?.len();
    let collections = db.list_collections()?.len();
    let notes = db.list_all_notes()?.len();
    let review_cards = db.list_all_review_cards()?.len();
    let review_logs = db.list_all_review_logs()?.len();
    let rules = db.list_rules()?.len();
    let total = feed_folders
        + feeds
        + content_items
        + db.list_all_feed_item_meta()?.len()
        + db.list_all_bookmark_meta()?.len()
        + highlights
        + tags
        + collections
        + notes
        + review_cards
        + review_logs
        + rules
        + db.list_all_content_item_tags()?.len()
        + db.list_all_collection_items()?.len()
        + db.list_all_feed_skipped_entries()?.len();
    Ok(BackupStats {
        feeds,
        content_items,
        highlights,
        tags,
        collections,
        notes,
        review_cards,
        rules,
        total,
    })
}

/// Restore a canonical backup archive from `reader` into `db`.
///
/// `db` must be empty (see [`Database::restore_backup`]). Every entry is read
/// and parsed before anything is written, and the rows are inserted in one
/// transaction, so a refused archive leaves `db` unchanged. The manifest is
/// validated: the archive must be a kento backup whose schema version is not
/// newer than `db`'s.
///
/// # Errors
///
/// Returns [`BackupError`] naming why the archive was refused: not a kento
/// backup, damaged, newer than this build, passphrase-protected (use
/// [`restore_encrypted`]), or out of space.
pub fn restore<R: Read + Seek>(db: &Database, reader: R) -> Result<BackupStats, BackupError> {
    restore_with_manifest(db, reader).map(|(stats, _)| stats)
}

/// [`restore`], also returning the archive's manifest (for previews).
pub(crate) fn restore_with_manifest<R: Read + Seek>(
    db: &Database,
    mut reader: R,
) -> Result<(BackupStats, BackupManifest), BackupError> {
    use zip::ZipArchive;

    let mut prefix = [0u8; ENCRYPTED_MAGIC.len()];
    let read = read_prefix(&mut reader, &mut prefix)?;
    let prefix = &prefix[..read];
    if is_encrypted_backup(prefix) {
        return Err(BackupError::PassphraseRequired);
    }
    reader.seek(SeekFrom::Start(0))?;

    let looks_like_zip = prefix.starts_with(b"PK");
    let mut archive = ZipArchive::new(reader).map_err(|e| {
        zip_error(e, |m| {
            if looks_like_zip {
                BackupError::Damaged(format!("unreadable archive: {m}"))
            } else {
                BackupError::NotABackup
            }
        })
    })?;

    if archive.index_for_name(entry::MANIFEST).is_none() {
        return Err(BackupError::NotABackup);
    }
    let manifest: BackupManifest = read_entry(&mut archive, entry::MANIFEST)?;
    if manifest.app != MANIFEST_APP {
        return Err(BackupError::NotABackup);
    }

    let current_version = db.schema_version()?;
    if manifest.schema_version > current_version {
        return Err(BackupError::NewerVersion {
            backup: manifest.schema_version,
            supported: current_version,
        });
    }

    let feed_folders: Vec<FeedFolder> = read_entry(&mut archive, entry::FEED_FOLDERS)?;
    let feeds: Vec<Feed> = read_entry(&mut archive, entry::FEEDS)?;
    let content_items: Vec<ContentItem> = read_entry(&mut archive, entry::CONTENT_ITEMS)?;
    let tags: Vec<Tag> = read_entry(&mut archive, entry::TAGS)?;
    let collections: Vec<Collection> = read_entry(&mut archive, entry::COLLECTIONS)?;
    let feed_item_meta: Vec<FeedItemMeta> = read_entry(&mut archive, entry::FEED_ITEM_META)?;
    let bookmark_meta: Vec<BookmarkMeta> = read_entry(&mut archive, entry::BOOKMARK_META)?;
    let highlight_meta: Vec<HighlightMeta> = read_entry(&mut archive, entry::HIGHLIGHT_META)?;
    let notes: Vec<Note> = read_entry_or_default(&mut archive, entry::NOTES)?;
    let review_cards: Vec<ReviewCard> = read_entry_or_default(&mut archive, entry::REVIEW_CARDS)?;
    let review_logs: Vec<ReviewLog> = read_entry_or_default(&mut archive, entry::REVIEW_LOGS)?;
    let rules: Vec<ContentRule> = read_entry_or_default(&mut archive, entry::CONTENT_RULES)?;
    let content_item_tags: Vec<(Uuid, Uuid)> = read_entry(&mut archive, entry::CONTENT_ITEM_TAGS)?;
    let collection_items: Vec<(Uuid, Uuid, i32)> =
        read_entry(&mut archive, entry::COLLECTION_ITEMS)?;
    let feed_skipped_entries: Vec<(Uuid, String)> =
        read_entry_or_default(&mut archive, entry::FEED_SKIPPED_ENTRIES)?;

    db.restore_backup(
        &feed_folders,
        &feeds,
        &content_items,
        &tags,
        &collections,
        &feed_item_meta,
        &bookmark_meta,
        &highlight_meta,
        &content_item_tags,
        &collection_items,
        &notes,
        &review_cards,
        &review_logs,
        &rules,
        &feed_skipped_entries,
    )
    .map_err(insert_error)?;

    let total = feed_folders.len()
        + feeds.len()
        + content_items.len()
        + tags.len()
        + collections.len()
        + feed_item_meta.len()
        + bookmark_meta.len()
        + highlight_meta.len()
        + notes.len()
        + review_cards.len()
        + review_logs.len()
        + rules.len()
        + content_item_tags.len()
        + collection_items.len()
        + feed_skipped_entries.len();

    Ok((
        BackupStats {
            feeds: feeds.len(),
            content_items: content_items.len(),
            highlights: highlight_meta.len(),
            tags: tags.len(),
            collections: collections.len(),
            notes: notes.len(),
            review_cards: review_cards.len(),
            rules: rules.len(),
            total,
        },
        manifest,
    ))
}

// ---------------------------------------------------------------------------
// Optional encrypted container (issue #182, WP-8)
// ---------------------------------------------------------------------------

/// Magic identifying an encrypted backup container (8 bytes).
///
/// The trailing `\x01\x00` are a fixed part of the identifier, not the version
/// — see [`ENCRYPTED_VERSION`]. A plaintext ZIP starts with `PK\x03\x04`, so the
/// two forms are unambiguous.
pub const ENCRYPTED_MAGIC: [u8; 8] = *b"KNTBAK\x01\x00";

/// Container-layout version written by [`export_encrypted`]. Bump when the byte
/// layout after the magic changes (a new KDF/AEAD, extra fields, …).
const ENCRYPTED_VERSION: u8 = 1;

/// Length of the per-archive Argon2id salt.
const ENCRYPTED_SALT_LEN: usize = 16;

/// AEAD associated-data label binding the container's purpose.
const ENCRYPTED_AAD: &[u8] = b"kento/v1/backup-archive";

/// Byte offset of the salt within an encrypted container.
const ENCRYPTED_SALT_OFFSET: usize = ENCRYPTED_MAGIC.len() + 1;

/// Byte offset of the sealed payload within an encrypted container.
const ENCRYPTED_BODY_OFFSET: usize = ENCRYPTED_SALT_OFFSET + ENCRYPTED_SALT_LEN;

/// Return `true` if `prefix` begins with the [`ENCRYPTED_MAGIC`] header, i.e.
/// the bytes are an encrypted backup rather than a plaintext ZIP.
///
/// A restorer can read just the first few bytes (the length of the magic) of a
/// file and branch between [`restore`] and [`restore_encrypted`].
#[must_use]
pub fn is_encrypted_backup(prefix: &[u8]) -> bool {
    prefix.len() >= ENCRYPTED_MAGIC.len() && prefix[..ENCRYPTED_MAGIC.len()] == ENCRYPTED_MAGIC
}

/// Write a full backup of `db` to `writer` as a passphrase-encrypted container.
///
/// The canonical ZIP archive (identical to [`export`]) is built in memory, then
/// wrapped as `MAGIC ‖ version ‖ salt ‖ aead_seal(argon2id_kek(passphrase, salt),
/// AAD, zip)`. Unlike [`export`], `writer` need not be seekable. Returns the same
/// [`BackupStats`] a plaintext export would.
///
/// # Errors
///
/// Returns [`BackupError`] if the library cannot be read, key derivation or
/// encryption fails, or the container cannot be written.
pub fn export_encrypted<W: Write>(
    db: &Database,
    mut writer: W,
    passphrase: &[u8],
) -> Result<BackupStats, BackupError> {
    let mut buf = Cursor::new(Vec::new());
    let stats = export(db, &mut buf)?;
    let zip_bytes = buf.into_inner();

    let salt = primitives::random_array::<ENCRYPTED_SALT_LEN>().map_err(|e| encrypt_error(&e))?;
    let kek = primitives::argon2id_kek(passphrase, &salt).map_err(|e| encrypt_error(&e))?;
    let sealed =
        primitives::aead_seal(&kek, ENCRYPTED_AAD, &zip_bytes).map_err(|e| encrypt_error(&e))?;

    let mut container = Vec::with_capacity(ENCRYPTED_BODY_OFFSET + sealed.len());
    container.extend_from_slice(&ENCRYPTED_MAGIC);
    container.push(ENCRYPTED_VERSION);
    container.extend_from_slice(&salt);
    container.extend_from_slice(&sealed);
    writer.write_all(&container)?;

    Ok(stats)
}

/// Restore a passphrase-encrypted backup container from `reader` into `db`.
///
/// Parses the [`export_encrypted`] container, decrypts the inner canonical ZIP,
/// and delegates to [`restore`]. `db` must be empty (see [`restore`]).
///
/// # Errors
///
/// Returns [`BackupError`]: `NotABackup` if the input is not an encrypted
/// kento backup, `Damaged` if it is truncated, `NewerVersion` if its container
/// version is newer than this build, `WrongPassphraseOrDamaged` if
/// authentication fails, or any error [`restore`] returns for the inner
/// archive.
pub fn restore_encrypted<R: Read>(
    db: &Database,
    reader: R,
    passphrase: &[u8],
) -> Result<BackupStats, BackupError> {
    restore_encrypted_with_manifest(db, reader, passphrase).map(|(stats, _)| stats)
}

/// [`restore_encrypted`], also returning the inner archive's manifest.
pub(crate) fn restore_encrypted_with_manifest<R: Read>(
    db: &Database,
    mut reader: R,
    passphrase: &[u8],
) -> Result<(BackupStats, BackupManifest), BackupError> {
    let mut data = Vec::new();
    reader.read_to_end(&mut data)?;

    if !is_encrypted_backup(&data) {
        return Err(BackupError::NotABackup);
    }
    if data.len() < ENCRYPTED_BODY_OFFSET {
        return Err(BackupError::Damaged(
            "encrypted backup is truncated".to_owned(),
        ));
    }
    let version = data[ENCRYPTED_MAGIC.len()];
    if version > ENCRYPTED_VERSION {
        return Err(BackupError::NewerVersion {
            backup: i64::from(version),
            supported: i64::from(ENCRYPTED_VERSION),
        });
    }
    if version != ENCRYPTED_VERSION {
        return Err(BackupError::Damaged(format!(
            "unknown encrypted backup version {version}"
        )));
    }

    let mut salt = [0u8; ENCRYPTED_SALT_LEN];
    salt.copy_from_slice(&data[ENCRYPTED_SALT_OFFSET..ENCRYPTED_BODY_OFFSET]);
    let sealed = &data[ENCRYPTED_BODY_OFFSET..];

    let kek = primitives::argon2id_kek(passphrase, &salt).map_err(decrypt_error)?;
    let zip_bytes = primitives::aead_open(&kek, ENCRYPTED_AAD, sealed).map_err(decrypt_error)?;

    restore_with_manifest(db, Cursor::new(zip_bytes))
}

/// Map a crypto error raised while *encrypting* a backup.
fn encrypt_error(err: &CryptoError) -> BackupError {
    BackupError::Io(format!("failed to encrypt backup archive: {err}"))
}

/// Map a crypto error raised while *decrypting* a backup: a failed
/// authentication means a wrong passphrase or an altered file.
fn decrypt_error(err: CryptoError) -> BackupError {
    match err {
        CryptoError::Decryption => BackupError::WrongPassphraseOrDamaged,
        other => BackupError::Damaged(format!("failed to decrypt backup archive: {other}")),
    }
}

/// Read up to `buf.len()` bytes from the start of `reader` (fewer for a short
/// file), returning how many were read.
fn read_prefix<R: Read>(reader: &mut R, buf: &mut [u8]) -> Result<usize, BackupError> {
    let mut filled = 0;
    while filled < buf.len() {
        let n = reader.read(&mut buf[filled..])?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    Ok(filled)
}

/// Write one pretty-printed JSON entry to the archive.
fn write_entry<W: Write + Seek, T: Serialize>(
    zip: &mut zip::ZipWriter<W>,
    opts: &zip::write::SimpleFileOptions,
    name: &str,
    data: &T,
) -> Result<(), BackupError> {
    zip.start_file(name, *opts)
        .map_err(|e| zip_error(e, |m| BackupError::Io(format!("ZIP entry {name}: {m}"))))?;
    serde_json::to_writer_pretty(&mut *zip, data).map_err(|e| match e.io_error_kind() {
        Some(_) => std::io::Error::from(e).into(),
        None => BackupError::Io(format!("JSON entry {name}: {e}")),
    })?;
    Ok(())
}

/// Read and parse a required JSON entry from the archive.
fn read_entry<R: Read + Seek, T: for<'de> Deserialize<'de>>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
) -> Result<T, BackupError> {
    let entry = archive.by_name(name).map_err(|e| {
        zip_error(e, |m| {
            BackupError::Damaged(format!("missing entry {name}: {m}"))
        })
    })?;
    serde_json::from_reader(entry)
        .map_err(|e| BackupError::Damaged(format!("unreadable entry {name}: {e}")))
}

/// Read an optional JSON entry, returning the type default when it is absent.
///
/// Used for tables added after the earliest backup format so that older archives
/// (which predate the entry) still restore cleanly.
fn read_entry_or_default<R: Read + Seek, T: for<'de> Deserialize<'de> + Default>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
) -> Result<T, BackupError> {
    if archive.index_for_name(name).is_none() {
        return Ok(T::default());
    }
    read_entry(archive, name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kento_core::content_type::ContentType;
    use kento_core::status::DocumentStatus;

    #[test]
    fn full_database_reports_insufficient_space() {
        let src = Database::open_in_memory().unwrap_or_else(|e| unreachable!("{e}"));
        let now = OffsetDateTime::now_utc();
        for i in 0..300 {
            let item = ContentItem {
                id: Uuid::new_v4(),
                url: Some(format!("https://example.com/{i}")),
                title: format!("Item {i}"),
                author: None,
                content_type: ContentType::Article,
                status: DocumentStatus::Inbox,
                content_text: Some("lorem ipsum ".repeat(200)),
                excerpt: None,
                published_at: None,
                created_at: now,
                updated_at: now,
                read_at: None,
            };
            src.insert_content_item(&item)
                .unwrap_or_else(|e| unreachable!("{e}"));
        }
        let mut archive = Cursor::new(Vec::new());
        export(&src, &mut archive).unwrap_or_else(|e| unreachable!("{e}"));

        // An empty destination capped at its current size: any insert overflows.
        let dst = Database::open_in_memory().unwrap_or_else(|e| unreachable!("{e}"));
        let pages: i64 = dst
            .connection()
            .query_row("PRAGMA page_count", [], |r| r.get(0))
            .unwrap_or_else(|e| unreachable!("{e}"));
        dst.connection()
            .execute_batch(&format!("PRAGMA max_page_count = {pages};"))
            .unwrap_or_else(|e| unreachable!("{e}"));

        let Err(err) = restore(&dst, Cursor::new(archive.into_inner())) else {
            unreachable!("restore into a full database must fail");
        };
        assert!(matches!(err, BackupError::InsufficientSpace), "{err:?}");
        assert!(
            dst.list_all_content_items()
                .unwrap_or_else(|e| unreachable!("{e}"))
                .is_empty()
        );
    }
}
