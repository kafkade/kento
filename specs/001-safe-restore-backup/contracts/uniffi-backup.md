# Contract: backup and restore across the UniFFI boundary

The Rust surface `kento-uniffi` exposes to `KentoKit` (ADR-019). Names are Rust; UniFFI
generates the Swift names (`prepare_restore` → `prepareRestore`). No call panics across the
boundary (N-08). All calls are synchronous; Swift calls them off the main actor.

## Errors

```text
enum RestoreError {
    NotABackup,                                   // not a kento archive
    Damaged { detail },                           // unreadable ZIP, bad or missing entry
    NewerVersion { backup: i64, supported: i64 }, // made by a newer kento
    PassphraseRequired,                           // protected file, no passphrase given
    WrongPassphraseOrDamaged,                     // authentication failed
    InsufficientSpace,                            // SQLITE_FULL or ENOSPC
    Busy,                                         // another restore or undo is in progress
    NothingToUndo,                                // no valid previous copy
    Io { detail },                                // any other file error
}
```

`detail` strings never contain library content, titles, URLs, or passphrases.

## Records and objects

```text
record RestorePreview {
    created_at: string (RFC 3339), schema_version: i64, encrypted: bool,
    items, highlights, notes, feeds, tags, collections, review_cards: u64,
    staged_bytes: u64,
}

record PreviousLibraryInfo { replaced_at: string (RFC 3339), size_bytes: u64 }

object PendingRestore {
    fn preview() -> RestorePreview
    fn commit(keep_previous: bool) -> Result<BackupSummary, RestoreError>
    fn cancel()                                   // idempotent; deletes the staged file
}
```

Dropping a `PendingRestore` without commit or cancel is the same as cancel. After `commit` or
`cancel`, further calls return `Busy`.

## `Library` methods

| Method | Behaviour | Requirements |
| --- | --- | --- |
| `prepare_restore(path, passphrase: Option<String>) -> Result<PendingRestore, RestoreError>` | Reads and validates the whole file into a staged database. Does not lock or change the live library. Returns `Busy` if a `PendingRestore` already exists. | FR-001, FR-005, FR-010 |
| `previous_library() -> Option<PreviousLibraryInfo>` | Info about the kept copy, if valid. | FR-017, FR-018 |
| `undo_last_restore() -> Result<BackupSummary, RestoreError>` | Replaces the library with the kept copy in one transaction, then deletes the copy. | FR-016, FR-017 |
| `remove_previous_library() -> Result<(), RestoreError>` | Deletes the kept copy. | FR-018 |
| `export_backup(path, passphrase: Option<String>) -> Result<BackupSummary, KentoError>` | Writes `path.partial`, then renames to `path`. Protected when a passphrase is given. Replaces today's `export_backup(path)`. | FR-009, FR-010, FR-011 |
| `export_opml(path) -> Result<u64, KentoError>` | Subscriptions with folders; returns the feed count. | FR-015 |
| `export_json(path) -> Result<u64, KentoError>` | Library in the `docs/export-format.md` schema; returns the item count. | FR-015 |
| `restore_backup(path)` | **Removed.** Its only caller is `SettingsView`, which moves to prepare and commit. | FR-001 |

`BackupSummary` keeps its fields and gains `highlights`.

## Invariants

1. Until `commit` begins, the live library is byte-for-byte untouched by a restore.
2. After any return, error, or termination, the live library is the original or the full
   result of the operation, never a mix (one SQLite transaction).
3. After a committed restore or undo, sync tables are empty and `is_sync_configured()` is
   `false` (D2).
4. `Library::open` runs the recovery rules in [data-model.md](../data-model.md) before
   returning.
5. An in-memory `Library` (`Library::new()`) supports prepare and commit, but never keeps a
   previous copy; `commit(true)` behaves as `commit(false)`.
