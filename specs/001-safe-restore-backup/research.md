# Research: Safe restore and backup on iPhone and Mac

Phase 0 for [plan.md](plan.md). Each entry records a decision, why, and what else was
considered. Code facts cite the tree at `8a4a1f4`.

## R1: How the library is replaced atomically

- **Decision**: Restore in two steps. **Prepare** writes the backup into a separate staged
  database file (a fresh database at the current schema), so every check runs before the
  library is touched. **Commit** copies the staged database into the live library inside
  **one SQLite transaction** on the live connection (`ATTACH` the staged file; delete every
  library table; `INSERT … SELECT` from the staged copy; `PRAGMA foreign_key_check`;
  `COMMIT`). Undo uses the same commit path, with the kept previous library as the source.
- **Rationale**: The app holds one `Library` object for its lifetime, with one
  `Mutex<Database>` (`crates/kento-uniffi/src/lib.rs:1194`, `AppEnvironment.swift`), so
  replacing the contents in place avoids closing, renaming, and reopening a file that another
  part of the app holds. The database runs in WAL mode (`crates/kento-storage/src/db.rs:247`),
  so a transaction interrupted by termination is rolled back on the next open: the library is
  either the original or the complete restore (FR-002). Staging on disk, rather than in
  memory, keeps a 20,000-item library out of RAM between the preview and the confirmation.
- **Alternatives considered**:
  - *Reset, then insert* (today): `reset()` commits before the archive is read, which is the
    bug.
  - *One transaction with in-memory data*: atomic, but holds the whole parsed library in
    memory while the reader looks at the preview.
  - *SQLite online backup API* (`rusqlite` `backup` feature): copies the whole file, but
    whether a multi-step copy into a WAL destination stays all-or-nothing is harder to show
    by test than one explicit transaction, and it needs a new feature flag.
  - *Rename files and reopen*: needs every holder of the connection to let go, and the
    missing-file window needs its own recovery rules.

## R2: Knowing after a crash whether a commit happened

- **Decision**: Add a local-only table, `local_library_state` (migration
  `V17__local_library_state.sql`), holding the library's `restore_id`. Each staged database
  gets a new `restore_id`, so a committed restore carries it into the live library. The kept
  previous copy records the `restore_id` it was kept for. On open, a previous copy whose id
  doesn't match the live library's id is stale and is deleted.
- **Rationale**: Files alone can't tell "crashed before commit" from "crashed after commit,
  before the rename". The marker has to change in the same transaction as the contents. The
  `settings` table can't hold it, because settings are a synced entity class
  (`crates/kento-storage/migrations/V13__sync_engine.sql:111`,
  `crates/kento-storage/src/sync.rs:1384`).
- **Alternatives considered**: a JSON sidecar (can't be updated in the same transaction);
  `PRAGMA user_version` (32 bits, and not copied by a table-level copy); the `sync_state`
  row (D2 clears it, and it isn't what it says it is).
- **Consequence**: schema version 16 → 17. Backups made after this change carry
  `schema_version` 17 and are refused by older builds, as today for any newer backup. Release
  notes must say so (AGENTS.md "Specs and releases").

## R3: Keeping the previous library (D3: B)

- **Decision**: On commit with undo kept, `VACUUM INTO` writes a compact copy of the live
  library to `previous/kento.previous.pending.db`, under the same lock and before the replace
  transaction. The copy's sync tables are cleared (D2) and it records the `restore_id` it was
  kept for. After the commit, the pending copy is renamed over `previous/kento.previous.db`,
  an atomic replace. On open, a pending copy is promoted if its id matches the live library,
  and deleted otherwise.
- **Rationale**: `VACUUM INTO` needs no extra dependency and gives a consistent single-file
  copy. A pending file keeps the old previous copy valid if a new restore is interrupted.
- **Alternatives considered**: copying the file bytes (needs a WAL checkpoint and the `-wal`
  file); keeping the copy inside the live database (doubles the live file and every query
  plan).

## R4: Storage location and device backup (ADR-020 §4)

- **Decision**: Put `previous/` and `restore-staging/` next to `kento.db` in the App Group
  directory, and exclude both from iCloud/device backup, as is already done for `blobs/`.
  `StorageLocation.resolve` creates and excludes them.
- **Rationale**: The previous copy is an undo aid, not data of record. Including it would
  double the library's share of the reader's iCloud quota.
- **Alternatives considered**: including it (more storage, and a device restore would bring
  back an undo that refers to a library that no longer exists).

## R5: Sync enrollment after a restore or undo (D2: A)

- **Decision**: The staged database is fresh, so its sync tables start empty, and the
  replace copies them, which clears enrollment. The previous copy has its sync tables
  cleared when it is made. After commit, the in-memory sync session is dropped
  (`Library.sync = None`).
- **Rationale**: The app never calls `configure_sync` today (no Swift caller), so enrollment
  is only these tables plus the in-memory session. The rule is recorded for #259.

## R6: Typed refusal reasons across the FFI (FR-005)

- **Decision**: Add `kento_storage::backup::BackupError` (thiserror) with
  `NotABackup`, `Damaged`, `NewerVersion { backup, supported }`, `PassphraseRequired`,
  `WrongPassphraseOrDamaged`, `InsufficientSpace`, `Io`. Map it to a new UniFFI error enum,
  `RestoreError`, with the same cases plus `Busy` and `NothingToUndo`.
- **Rationale**: Today the reasons are `StorageError::Generic` strings
  (`crates/kento-storage/src/backup.rs:247-264`), so Swift can't show plain-language messages.
  ADR-019 maps errors at the boundary; a dedicated error type keeps `KentoError` unchanged for
  other calls. SQLite `SQLITE_FULL` and `ENOSPC` map to `InsufficientSpace`.
- **Note**: A wrong passphrase and a tampered encrypted file fail authentication the same way
  (`restore_encrypted`, AEAD), so one case covers both.

## R7: Passphrase backups (D1: A)

- **Decision**: Expose the existing `export_encrypted` and `restore_encrypted` container
  (`backup.rs:333-440`, version 1) unchanged. Export takes an optional passphrase. Prepare
  detects a protected file by its magic and returns `PassphraseRequired` when none was given.
- **Rationale**: The format exists and is tested
  (`crates/kento-storage/tests/encrypted_backup.rs`). No format change.
- **Risk**: The encrypted container is decrypted in memory (AEAD over the whole archive).
  SC-003's scale test measures peak memory at alpha size.

## R8: No partial backup file (FR-011)

- **Decision**: `export_backup` writes to `<dest>.partial`, syncs, and renames to `<dest>`.
  Swift then hands the finished file to the system exporter.
- **Rationale**: A rename is atomic on APFS; a failed export leaves no file to share.

## R9: Keeping the interface responsive and handling backgrounding (FR-012, N-08)

- **Decision**: Swift calls prepare, commit, undo, and export from a detached task, never the
  main actor. Commit and undo show a full-screen, non-dismissable progress view and hold an
  expiring background activity (`ProcessInfo.performExpiringActivity`, available on iOS and
  macOS). The share-capture finalizer is paused while a restore is prepared or committing.
- **Rationale**: Commit holds the database lock for the copy and the replace, so other
  database calls wait. A modal view stops the reader from issuing them. If iOS terminates the
  app mid-commit (for example for a file lock held in the App Group container while
  suspended), WAL rollback leaves the original (R1). Prepare can be cancelled; commit can't
  be, and doesn't need to be.

## R10: Share captures during a restore (FR-013)

- **Decision**: `AppEnvironment` skips `finalizePendingCaptures()` while a restore is pending
  or committing, and runs it once afterwards.
- **Rationale**: The finalizer deletes a staged capture only after ingesting it
  (`apps/ios/Kento/App/StagingFinalizer.swift:39-41`), and the share extension never opens
  the database (ADR-021). Captures that wait in the staging folder are ingested into the
  resulting library exactly once.

## R11: Free space (FR-019)

- **Decision**: Prepare reports the staged database's size. Before commit, Swift reads
  `volumeAvailableCapacityForImportantUsage` and offers undo only if the free space is at
  least the live database size (the previous copy) plus the staged size (WAL growth during
  the replace) plus 10%. Otherwise the confirmation says undo isn't available and offers
  "Restore without undo" or "Cancel". Running out of space anyway maps to
  `InsufficientSpace`, and the transaction rolls back.
- **Rationale**: Rust has no portable free-space API without a new crate. The volume query
  is the platform's own estimate.

## R12: OPML and JSON export in the app (FR-015)

- **Decision**: Add `export_opml(path)` and `export_json(path)` to `kento-uniffi`. They build
  the output with `kento_feed::generate_opml` and `kento_export::build_json_export` the same
  way the CLI does (`crates/kento-cli/src/main.rs:2695-2710, 3040-3100`). This adds
  `kento-feed` and `kento-export` as dependencies of `kento-uniffi`.
- **Rationale**: Both crates are active and Apache-2.0. The CLI's assembly code stays where
  it is, because the CLI isn't built in CI and moving code out of it can't be verified there.
- **Alternatives considered**: moving the assembly into a shared crate (would need a crate
  that depends on both storage and export; can follow later).

## R13: Sharing on Mac (FR-009)

- **Decision**: Replace the UIKit-only `UIActivityViewController` wrapper
  (`SettingsView.swift:190`) with SwiftUI `fileExporter` (Save to Files) and `ShareLink`. Both
  are multiplatform.
- **Rationale**: Prepares Settings for the multiplatform target (#248, R-13) without
  platform conditionals. Mac acceptance is blocked until #248 lands.

## R14: Proving "record-for-record identical" (SC-001, SC-006)

- **Decision**: A test helper dumps every library table (the same list as the replace) as
  sorted JSON rows, and compares the dumps. A guard test fails when `sqlite_master` has a
  table that's on neither the replaced nor the local-only list, so a future migration can't
  silently escape restore or the comparison.
- **Interruption**: Fault tests re-run the test binary as a child process with
  `KENTO_FAULT_AT=<stage>`. Under the `fault-injection` feature, the code calls
  `std::process::abort()` at that stage: after staging; after the previous copy; inside the
  replace transaction after the deletes; after the commit but before the rename; and inside
  the undo transaction. The parent reopens with `Library::open` and checks the result.
  `cargo test --all-features` enables the feature, and aborting happens only when the
  variable is set.

## R15: Dependency on #247 (empty library seeding)

- **Finding**: `Library::open` seeds the demo corpus into any empty database
  (`crates/kento-uniffi/src/lib.rs:1289-1295`). Restoring a valid but empty backup and then
  relaunching would seed demo content into it.
- **Decision**: Not fixed here. #247 (R-01) removes seeding from real libraries. The
  empty-backup relaunch check in the verification table is blocked on #247.
