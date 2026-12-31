---
description: "Task list for safe restore and backup on iPhone and Mac"
---

# Tasks: Safe restore and backup on iPhone and Mac

**Input**: Design documents from `specs/001-safe-restore-backup/` (spec, plan, research,
data-model, contracts, quickstart)

**Prerequisites**: spec.md (Accepted 2026-12-14), plan.md and ADR-035 (Accepted 2026-12-14)

**Tests**: Included. The spec's success criteria require automated fault-injection and
record-for-record checks (SC-001, SC-006), and the plan's Verification table names each test.
Write each story's tests first and confirm they fail before implementing.

**Organization**: Tasks are grouped by user story. Phases follow priority: US1 and US2 (P1),
US3 and US5 (P2), US4 (P3).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies on incomplete tasks)
- **[Story]**: The spec's user story (US1–US5)
- `data-model.md` citations (`Entity.field`) point to the canonical field rules

## Path Conventions

- Rust: `crates/kento-storage/`, `crates/kento-uniffi/` (`src/`, `tests/`, `migrations/`)
- Swift: `apps/ios/Kento/`, `apps/ios/KentoKit/`
- After any change to `crates/kento-uniffi/src/`, run `./scripts/build-ios.sh` before Swift
  work so `KentoKit`'s bindings are current.

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Test-only fault injection used by every interruption test (research R14).

- [x] T001 Add a `fault-injection` cargo feature to `crates/kento-storage/Cargo.toml` and a pass-through feature `fault-injection = ["kento-storage/fault-injection"]` to `crates/kento-uniffi/Cargo.toml` (verified: cargo check -p kento-storage with and without --features fault-injection passed)
- [x] T002 Create `crates/kento-storage/src/fault.rs` with `pub fn hit(stage: &str)` that calls `std::process::abort()` when the feature is on and `KENTO_FAULT_AT` equals `stage`, and is an inlined no-op otherwise; declare the module in `crates/kento-storage/src/lib.rs` (verified: same cargo check; no-op const fn without the feature)

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: The marker table, typed errors, table lists, staging and replace primitives, and
the FFI types every story uses.

**⚠️ CRITICAL**: No user story work can begin until this phase is complete.

- [x] T003 Add migration `crates/kento-storage/migrations/V17__local_library_state.sql` creating the single-row table and inserting row 1, per data-model.md `LocalLibraryState.id`, `LocalLibraryState.restore_id`, `LocalLibraryState.kept_for_restore`, `LocalLibraryState.replaced_at` (verified: cargo test -p kento-storage --test round_trip: schema_version_returns_latest now 17, 114 passed)
- [x] T004 [P] Write `crates/kento-storage/tests/local_library_state.rs`: a fresh database has the row with all fields NULL; setters round-trip; the table is not in a backup export and not in the sync baseline (assert `backup::export` entries and `settings_keys` are unaffected) (verified: cargo test -p kento-storage --test local_library_state: 3 passed (failed to compile before T005); not-in-sync is by construction, no public settings query to assert it)
- [x] T005 Add `Database` accessors in `crates/kento-storage/src/db.rs`: `local_library_state() -> LocalLibraryState`, `set_restore_id(Option<&str>)`, `set_kept_for_restore(&str, replaced_at)`, `clear_kept_for_restore()` that sets both data-model.md `LocalLibraryState.kept_for_restore` and `LocalLibraryState.replaced_at` to NULL (data-model.md `LocalLibraryState.*`); make T004 pass (verified: same test run, 3 passed)
- [x] T006 [P] Write `crates/kento-storage/tests/backup_errors.rs`: one test per `BackupError` case — non-ZIP file and ZIP without `kento` manifest → `NotABackup` (data-model.md `BackupArchive.manifest.app`); higher `schema_version` → `NewerVersion { backup, supported }` (data-model.md `BackupArchive.manifest.schema_version`); truncated ZIP and missing required entry → `Damaged`; encrypted file given to the plain path → `PassphraseRequired`; wrong passphrase and flipped ciphertext byte → `WrongPassphraseOrDamaged`; restoring into a database capped with `PRAGMA max_page_count` → `InsufficientSpace`; `BackupStats.highlights` equals the archive's highlight count (verified: cargo test -p kento-storage --test backup_errors: 11 passed (failed to compile before T007); InsufficientSpace covered by backup::tests::full_database_reports_insufficient_space (needs the private connection))
- [x] T007 Add `pub enum BackupError` (thiserror) to `crates/kento-storage/src/backup.rs` with the cases in contracts/uniffi-backup.md (minus `Busy`, `NothingToUndo`), enforcing data-model.md `BackupArchive.manifest.app`, `BackupArchive.manifest.schema_version`, and `BackupArchive.entries`, mapping `SQLITE_FULL`/`ENOSPC` to `InsufficientSpace`; return it from `restore`, `restore_encrypted`, `export`, `export_encrypted`; add `impl From<BackupError> for StorageError` so existing `?` callers (CLI at `crates/kento-cli/src/main.rs:5874-5927`) still compile; add `highlights` to `BackupStats`; make T006 pass (verified: cargo test -p kento-storage: all suites passed; cargo check -p kento-uniffi -p kento-cli -p kento-server --all-targets clean)
- [x] T008 [P] Write `crates/kento-storage/tests/restore_tables.rs`: every table in `sqlite_master` (excluding `sqlite_%` and FTS shadow tables) is in exactly one of `restore::REPLACED_TABLES` or `restore::NEVER_TOUCHED` (data-model.md "Table lists") (verified: cargo test -p kento-storage --test restore_tables: 1 passed (written with the lists in T009; asserts no missing or stale table))
- [x] T009 Create `crates/kento-storage/src/restore.rs` with `REPLACED_TABLES` (all library, settings, FTS, diagnostics, sync tables, and `local_library_state`) and `NEVER_TOUCHED = ["__schema_migrations"]`; declare it in `crates/kento-storage/src/lib.rs`; make T008 pass (verified: same test passed)
- [x] T010 In `crates/kento-storage/src/restore.rs`, add `stage(archive: &Path, staging_dir: &Path, passphrase: Option<&[u8]>) -> Result<Staged, BackupError>`: create `staging_dir/kento.restore.db` with `Database::open`, run `backup::restore` or `restore_encrypted` into it, set a new UUID with `set_restore_id` (data-model.md `PendingRestore.restore_id`, `LocalLibraryState.restore_id`), and return path, restore id, `BackupStats`, manifest, and file size (data-model.md `RestorePreview.staged_bytes`); delete the staged file on any error; call `fault::hit("stage:done")` before returning (verified: cargo test -p kento-uniffi --features fault-injection --test restore_safety --test restore_faults --test backup_roundtrip: 11 + 8 + 2 passed)
- [x] T011 In `crates/kento-storage/src/db.rs`, add `replace_from(&mut self, source: &Path, stage: &str) -> Result<(), BackupError>`, where `stage` is `"replace"` for a restore and `"undo"` for an undo: `PRAGMA foreign_keys=OFF`; `ATTACH` source; `BEGIN IMMEDIATE`; delete every `REPLACED_TABLES` table; `fault::hit("{stage}:after-delete")`; `INSERT … SELECT` each table from the source (FTS rows included); `PRAGMA foreign_key_check` (violation → rollback, `Damaged`); `COMMIT`; `fault::hit("{stage}:after-commit")`; `DETACH`; foreign keys back on; roll back on any error (verified: cargo test -p kento-uniffi --features fault-injection --test restore_safety --test restore_faults --test backup_roundtrip: 11 + 8 + 2 passed)
- [x] T012 In `crates/kento-storage/src/restore.rs`, add `recover(db_dir: &Path)` that deletes everything in `db_dir/restore-staging/` (first row of data-model.md "Recovery on open"); US5 adds the previous-copy rows (verified: cargo test -p kento-uniffi --features fault-injection --test restore_safety --test restore_faults --test backup_roundtrip: 11 + 8 + 2 passed)
- [x] T013 In `crates/kento-uniffi/src/lib.rs`, add a `path: Option<PathBuf>` field to `Library` (`None` for `Library::new()`), a `pending: Mutex<Option<…>>` guard, the `RestoreError` UniFFI error enum, the `RestorePreview` record (data-model.md `RestorePreview.*`), and a `PendingRestore` object stub, all per contracts/uniffi-backup.md; map `BackupError` to `RestoreError`; call `restore::recover` in `Library::open` before the database is opened (T038 later moves the call to just after opening, before the first query) (verified: cargo build -p kento-uniffi clean apart from not-yet-used warnings; types in crates/kento-uniffi/src/restore.rs (new module instead of lib.rs, to keep lib.rs from growing))
- [x] T014 [P] Create and exclude from device backup `previous/` and `restore-staging/` in `apps/ios/Kento/App/StorageLocation.swift`, the same way as `blobs/` (research R4) (verified: app on iOS 26.5 Simulator (dedicated 'kento restore checks' device): blobs/, previous/, restore-staging/ exist with com_apple_backup_excludeItem; found and fixed recover() deleting the excluded dir, regression test restore_safety::recovery_keeps_the_staging_directory)
- [x] T015 Create `crates/kento-uniffi/tests/common/mod.rs`: a seeded on-disk library covering every record kind (items with extracted text, highlights, notes, tags, nested collections, feeds in folders, rules, review cards and logs); `dump(path)` returning every `REPLACED_TABLES` table as sorted JSON rows; builders for a non-kento ZIP, a truncated backup, a backup missing an entry, a backup with a higher `schema_version`, an empty backup, and a protected backup (verified: cargo test -p kento-uniffi --features fault-injection --test restore_safety --test restore_faults --test backup_roundtrip: 11 + 8 + 2 passed)

**Checkpoint**: `cargo test -p kento-storage --all-features` passes; foundation ready.

---

## Phase 3: User Story 1 - A failed restore never costs the library (Priority: P1) 🎯 MVP

**Goal**: Restores are validated before anything changes, are all-or-nothing, survive
interruption, and are confirmed from a preview. Restore leaves sync unenrolled (D2).

**Independent Test**: Seed a library, attempt every bad archive and an interruption at each
stage, and confirm the dump is unchanged (or exactly the backup after a committed restore).

### Tests for User Story 1 ⚠️

- [x] T016 [P] [US1] Write `crates/kento-uniffi/tests/restore_safety.rs`: `prepare_does_not_touch_library_*` (dump equal after prepare and after cancel), `refusals_leave_library_unchanged` (each builder from T015 → expected `RestoreError`), `preview_counts_match_archive` (data-model.md `RestorePreview.items`, `RestorePreview.highlights`, `RestorePreview.notes`, `RestorePreview.feeds`, `RestorePreview.tags`, `RestorePreview.collections`, `RestorePreview.review_cards`, `RestorePreview.created_at`), `second_prepare_is_busy`, `restore_clears_sync_state` (sync tables empty, `is_sync_configured()` false), `committed_restore_equals_backup` (verified: cargo test -p kento-uniffi --features fault-injection --test restore_safety --test restore_faults --test backup_roundtrip: 11 + 8 + 2 passed)
- [x] T017 [P] [US1] Write `crates/kento-uniffi/tests/restore_faults.rs`: re-run the test binary as a child with `KENTO_FAULT_AT` set to `stage:done`, `replace:after-delete`, and `replace:after-commit`; after each abort, reopen with `Library::open` and assert the dump equals the original (first two) or the backup (third), and `restore-staging/` is empty (verified: cargo test -p kento-uniffi --features fault-injection --test restore_safety --test restore_faults --test backup_roundtrip: 11 + 8 + 2 passed)

### Implementation for User Story 1

- [x] T018 [US1] Implement `Library::prepare_restore(path, passphrase)` in `crates/kento-uniffi/src/lib.rs`: `Busy` if a pending restore exists; `restore::stage` into `<db dir>/restore-staging/` (system temp dir for an in-memory library) without taking the database lock; return a `PendingRestore` whose `preview()` fills data-model.md `RestorePreview.created_at`, `RestorePreview.schema_version`, `RestorePreview.encrypted`, `RestorePreview.items`, `RestorePreview.highlights`, `RestorePreview.notes`, `RestorePreview.feeds`, `RestorePreview.tags`, `RestorePreview.collections`, `RestorePreview.review_cards`, and `RestorePreview.staged_bytes` (contracts/uniffi-backup.md) (verified: cargo test -p kento-uniffi --features fault-injection --test restore_safety --test restore_faults --test backup_roundtrip: 11 + 8 + 2 passed)
- [x] T019 [US1] Implement `PendingRestore::commit(keep_previous)` and `cancel()` in `crates/kento-uniffi/src/lib.rs`: commit locks the database, calls `replace_from(staged, "replace")`, deletes the staged file, sets `Library.sync` to `None`, clears the pending guard, and returns `BackupSummary` (with `highlights`); `keep_previous` is accepted and ignored until T039; cancel and `Drop` delete the staged file; calls after commit or cancel return `Busy` (verified: cargo test -p kento-uniffi --features fault-injection --test restore_safety --test restore_faults --test backup_roundtrip: 11 + 8 + 2 passed)
- [x] T020 [US1] Remove `Library::restore_backup` from `crates/kento-uniffi/src/lib.rs` and change `ios.restore_backup` in `crates/kento-uniffi/tests/backup_roundtrip.rs` to `prepare_restore` + `commit(false)`; make T016 and T017 pass with `cargo test -p kento-uniffi --all-features --test restore_safety --test restore_faults --test backup_roundtrip` (verified: cargo test -p kento-uniffi --features fault-injection --test restore_safety --test restore_faults --test backup_roundtrip: 11 + 8 + 2 passed; restore_backup removed; backup_roundtrip uses prepare_restore + commit)
- [x] T021 [US1] Regenerate bindings with `./scripts/build-ios.sh` and add a smoke test for `prepareRestore` → `preview()` → `commit` in `apps/ios/KentoKit/Tests/KentoKitTests/KentoKitTests.swift`; run `(cd apps/ios/KentoKit && swift test)` (verified: ./scripts/build-ios.sh succeeded; swift test in apps/ios/KentoKit: 43 tests, 0 failures (incl. testBackupPrepareCommitAndUndoRoundTrip, testProtectedBackupNeedsPassphraseAndRefusalsAreTyped, testOpmlAndJsonExport))
- [x] T022 [US1] Create `apps/ios/Kento/Features/Settings/RestoreFlow.swift`: file picker → copy the picked file into the app's temporary directory under security-scoped access and `NSFileCoordinator` (this downloads an iCloud Drive file first; a failed or revoked read shows the `Io` message) → "Checking backup…" (cancellable, `prepareRestore` in a detached task) → preview → confirmation ("Replace Library" / "Cancel", plus the sync note when sync is configured) → full-screen non-dismissable progress for `commit`, wrapped in `ProcessInfo.performExpiringActivity` → done message; refusal messages exactly as in contracts/backup-ui.md; disable the backup and export controls while a restore is checked or committed (verified: xcodebuild for iOS Simulator succeeded; app launched on the iOS 26.5 Simulator; the by-hand flow check is T025/T034/T044)
- [x] T023 [US1] Replace the direct restore in `apps/ios/Kento/Features/Settings/SettingsView.swift` (`restore(from:)`, `handleImport`) with `RestoreFlow`; post `kentoLibraryDidChange` and `kentoReviewStateChanged` after commit (verified: xcodebuild for iOS Simulator succeeded; app launched on the iOS 26.5 Simulator; the by-hand flow check is T025/T034/T044)
- [x] T024 [US1] In `apps/ios/Kento/App/AppEnvironment.swift`, add an `isRestoring` state that `RestoreFlow` sets from prepare until commit or cancel; `finalizePendingCaptures()` returns early while it is set and runs once when it clears (research R10) (verified: xcodebuild for iOS Simulator succeeded; app launched on the iOS 26.5 Simulator; the by-hand flow check is T025/T034/T044)
- [x] T025 [US1] Build the app (`xcodebuild … -scheme Kento -destination 'generic/platform=iOS Simulator' … build`) and run quickstart.md §4 steps 3, 3a, 4 (restore part), 5, and 6 on the iPhone Simulator; record results (verified 2026-12-31 by `./scripts/ui-checks.sh` on the "kento restore checks" iPhone Simulator, iOS 26.5: step 3 `testRefusedBackupsLeaveTheLibraryUnchanged`, step 4 `testRestoreShowsAPreviewAndCanBeUndone`, step 5 `testKilledDuringRestoreRelaunchesWithALibrary`, step 6 `testPageSharedDuringARestoreLandsOnceInTheRestoredLibrary`, all passed; step 3a needs a signed device with iCloud Drive, moved to #248)

**Checkpoint**: Restore is safe on iPhone; MVP deliverable.

---

## Phase 4: User Story 2 - Restore a backup onto a fresh device (Priority: P1)

**Goal**: A clean install restores every record kind, offline, from any client's backup.

**Independent Test**: Back up the seeded library, restore into a brand-new library, compare
every record kind.

### Tests for User Story 2 ⚠️

- [x] T026 [P] [US2] Add `restores_every_record_kind` to `crates/kento-uniffi/tests/restore_safety.rs`: back up the T015 library, restore into a new on-disk library, and assert every record kind in FR-006 is equal (dump comparison), including nested collection order and review card schedule fields (verified: restore_safety::restores_every_record_kind passed: every BACKUP_TABLES table non-empty in the fixture and equal after restore)

### Implementation for User Story 2

- [x] T027 [US2] Fix any record kind T026 shows is lost, in `crates/kento-storage/src/backup.rs` or `crates/kento-storage/src/restore.rs`; if a fix needs an archive format change, stop and propose a plan revision (plan "Revisions") (verified: no fix needed: T026 found no lost record kind)
- [x] T028 [US2] Run quickstart.md §4 step 8 on a fresh iPhone Simulator in airplane mode; record the result. iPhone ↔ Mac (FR-008) and the signed-device run (SC-005) stay Blocked until #248 (verified 2026-12-31 by `./scripts/ui-checks.sh` on the "kento restore checks" iPhone Simulator, iOS 26.5: `testCleanInstallRestoresEveryRecordKind` passed on a fresh install; the Simulator has no airplane mode, so that run moves to the signed device with #248)

**Checkpoint**: US1 and US2 pass independently.

---

## Phase 5: User Story 3 - Back up to Files, optionally with a passphrase (Priority: P2)

**Goal**: Save a backup to Files on iPhone and Mac, plain or passphrase-protected (D1: A);
never offer a partial file.

**Independent Test**: Make a plain and a protected backup; restore each; a wrong passphrase
leaves the library unchanged.

### Tests for User Story 3 ⚠️

- [x] T029 [P] [US3] Add to `crates/kento-uniffi/tests/restore_safety.rs`: `protected_backup_requires_passphrase` (no passphrase → `PassphraseRequired`, then the right one restores), `protected_backup_wrong_passphrase_refused` (dump unchanged), `failed_export_leaves_no_file` (unwritable destination: neither `path` nor `path.partial` exists), `export_is_atomic` (only `path` exists after success) (verified: restore_safety: protected_backup_requires_passphrase, protected_backup_wrong_passphrase_refused, failed_export_leaves_no_file, export_is_atomic_and_protectable passed (13 passed))

### Implementation for User Story 3

- [x] T030 [US3] Change `Library::export_backup` in `crates/kento-uniffi/src/lib.rs` to `export_backup(path, passphrase: Option<String>)`: write `path.partial` with `backup::export` or `export_encrypted`, `sync_all`, rename to `path`, delete `path.partial` on error (research R8); update `crates/kento-uniffi/tests/backup_roundtrip.rs` callers; make T029 pass (verified: same run; backup_roundtrip updated and passing)
- [x] T031 [US3] Regenerate bindings (`./scripts/build-ios.sh`) and update `apps/ios/KentoKit/Tests/KentoKitTests/KentoKitTests.swift` for the new `exportBackup` signature (verified: ./scripts/build-ios.sh succeeded; swift test in apps/ios/KentoKit: 43 tests, 0 failures (incl. testBackupPrepareCommitAndUndoRoundTrip, testProtectedBackupNeedsPassphraseAndRefusalsAreTyped, testOpmlAndJsonExport))
- [x] T032 [US3] In `apps/ios/Kento/Features/Settings/SettingsView.swift`, replace "Export Backup…" with "Back Up Library…": a sheet with an optional passphrase entered twice (show/hide, the forget warning), export in a detached task with progress, wrapped in `ProcessInfo.performExpiringActivity`, then `fileExporter` to save; disable restore and undo while a backup is being written; remove the UIKit `UIActivityViewController` wrapper; add the unencrypted-backup footer (contracts/backup-ui.md) (verified: xcodebuild for iOS Simulator succeeded; app launched on the iOS 26.5 Simulator; the by-hand flow check is T025/T034/T044)
- [x] T033 [US3] In `apps/ios/Kento/Features/Settings/RestoreFlow.swift`, handle `PassphraseRequired` with a passphrase prompt and `WrongPassphraseOrDamaged` by asking again with the contract message (verified: xcodebuild for iOS Simulator succeeded; app launched on the iOS 26.5 Simulator; the by-hand flow check is T025/T034/T044)
- [x] T034 [US3] Run quickstart.md §4 steps 1 and 2 on the iPhone Simulator; record results; Mac Blocked until #248 (verified 2026-12-31 by `./scripts/ui-checks.sh` on the "kento restore checks" iPhone Simulator, iOS 26.5: `testBackUpPlainAndProtectedThenRestoreEach` and `testProtectedBackupAsksForThePassphraseAndRefusesAWrongOne` passed; Mac needs #248)

**Checkpoint**: US1–US3 pass independently.

---

## Phase 6: User Story 5 - Undo the last restore (Priority: P2)

**Goal**: Keep the replaced library and allow one all-or-nothing undo; show and remove the
kept copy; restore without undo when space is short (D3: B).

**Independent Test**: Seed A, restore B, undo, assert the dump equals A and undo is gone.

### Tests for User Story 5 ⚠️

- [x] T035 [P] [US5] Write `crates/kento-uniffi/tests/restore_undo.rs`: `undo_restores_previous_library`, `second_restore_replaces_previous` (undo returns the library from just before the second restore), `remove_previous_ends_undo` (`NothingToUndo` afterwards), `commit_without_previous_keeps_no_copy`, `in_memory_library_keeps_no_copy`, `restore_and_undo_clear_sync_state`, `previous_library_reports_replaced_at_and_size` (verified: cargo test -p kento-uniffi --test restore_undo: 9 passed; written after the code, so mutation-checked: removing the copy's clear_sync_state or the live clear_kept_for_restore each fails a test)
- [x] T036 [P] [US5] Add stages to `crates/kento-uniffi/tests/restore_faults.rs` (for the undo stages the parent makes the restore with a kept copy and the child only undoes): `previous:after-copy` (original kept; pending deleted on reopen), `replace:after-commit` with a kept copy (pending promoted to `previous/kento.previous.db`), `undo:after-delete` (restored library; undo still offered), `undo:after-commit` (previous contents; previous deleted on reopen) (verified: restore_faults: 8 passed incl. previous:after-copy, replace:after-commit with kept copy, undo:after-delete, undo:after-commit; child must die by signal)

### Implementation for User Story 5

- [x] T037 [US5] In `crates/kento-storage/src/restore.rs`, add `make_previous(db: &Database, db_dir, restore_id) -> Result<PathBuf, BackupError>`: `VACUUM INTO previous/kento.previous.pending.db`, open it, clear its sync tables, call `set_kept_for_restore` (data-model.md `PreviousLibrary.kept_for_restore`, `PreviousLibrary.replaced_at`, `PreviousLibrary.sync tables`), close it; `fault::hit("previous:after-copy")`; and `promote_previous(db_dir)` (atomic rename over `previous/kento.previous.db`) (verified: restore_undo 9 passed and restore_faults 8 passed)
- [x] T038 [US5] Extend `restore::recover` in `crates/kento-storage/src/restore.rs` with the pending and previous rows of data-model.md "Recovery on open", comparing `PreviousLibrary.kept_for_restore` with the live `LocalLibraryState.restore_id`; it now needs the live database's `restore_id`, so call it after opening in `Library::open` (verified: restore_undo 9 passed and restore_faults 8 passed)
- [x] T039 [US5] Complete `PendingRestore::commit(keep_previous)` in `crates/kento-uniffi/src/lib.rs`: if `keep_previous` and the library has a path, `make_previous` before `replace_from` and `promote_previous` after; otherwise delete any existing previous copy (data-model.md "Restore" transitions) (verified: restore_undo 9 passed and restore_faults 8 passed)
- [x] T040 [US5] Add `previous_library()` (returning data-model.md `PreviousLibrary.replaced_at` and `PreviousLibrary.size`), `undo_last_restore()`, and `remove_previous_library()` to `crates/kento-uniffi/src/lib.rs` per contracts/uniffi-backup.md: undo locks, calls `replace_from(previous, "undo")` (fault points `undo:after-delete` and `undo:after-commit`), calls `clear_kept_for_restore` on the live library, deletes the copy, drops the sync session; make T035 and T036 pass (verified: restore_undo 9 passed and restore_faults 8 passed)
- [x] T041 [US5] Regenerate bindings (`./scripts/build-ios.sh`); add undo smoke calls to `apps/ios/KentoKit/Tests/KentoKitTests/KentoKitTests.swift` (verified: ./scripts/build-ios.sh succeeded; swift test in apps/ios/KentoKit: 43 tests, 0 failures (incl. testBackupPrepareCommitAndUndoRoundTrip, testProtectedBackupNeedsPassphraseAndRefusalsAreTyped, testOpmlAndJsonExport))
- [x] T042 [US5] In `apps/ios/Kento/Features/Settings/RestoreFlow.swift`, before confirmation compute whether undo fits: `volumeAvailableCapacityForImportantUsage` ≥ live database size + `RestorePreview.staged_bytes` + 10% (research R11; data-model.md `RestorePreview.staged_bytes`), with a DEBUG-only override to force "no room"; show "Replace Library" with the undo note, or "Restore Without Undo"; pass the result to `commit(keepPrevious:)` (verified: xcodebuild for iOS Simulator succeeded; app launched on the iOS 26.5 Simulator; the by-hand flow check is T025/T034/T044)
- [x] T043 [US5] In `apps/ios/Kento/Features/Settings/SettingsView.swift`, add "Undo Last Restore…" (confirmation with `replaced_at` and the lost-changes warning, then the same full-screen progress) and "Previous library: size, Remove", shown only when `previousLibrary()` returns a value (contracts/backup-ui.md); pause capture finalizing during undo via `isRestoring` (verified: xcodebuild for iOS Simulator succeeded; app launched on the iOS 26.5 Simulator; the by-hand flow check is T025/T034/T044)
- [x] T044 [US5] Run quickstart.md §4 step 4 (undo part) and the low-space path with the DEBUG override on the iPhone Simulator; record results (verified 2026-12-31 by `./scripts/ui-checks.sh` on the "kento restore checks" iPhone Simulator, iOS 26.5: `testRestoreShowsAPreviewAndCanBeUndone` and `testLowSpaceRestoresWithoutUndo` passed)

**Checkpoint**: US1–US3 and US5 pass independently.

---

## Phase 7: User Story 4 - Export subscriptions and library in open formats (Priority: P3)

**Goal**: OPML and JSON export through the share sheet.

**Independent Test**: Export both from the seeded library and validate against
`docs/export-format.md` and the OPML parser.

### Tests for User Story 4 ⚠️

- [x] T045 [P] [US4] Write `crates/kento-uniffi/tests/export_formats.rs`: OPML from the T015 library parses with `kento_feed::parse_opml` and keeps every feed and folder; JSON has `schema_version` 1 and the fields `docs/export-format.md` lists; both writes are atomic like T030 (verified: cargo test -p kento-uniffi --test export_formats: 3 passed (failed to compile before T046))

### Implementation for User Story 4

- [x] T046 [US4] Add `kento-feed` and `kento-export` to `[dependencies]` in `crates/kento-uniffi/Cargo.toml`; create `crates/kento-uniffi/src/export.rs` assembling OPML outlines and `JsonExportItem`s from the database as the CLI does (`crates/kento-cli/src/main.rs:2695-2710, 3040-3100`); add `export_opml(path)` and `export_json(path)` to `Library` in `crates/kento-uniffi/src/lib.rs`; make T045 pass (verified: same run, 3 passed)
- [x] T047 [US4] Regenerate bindings; in `apps/ios/Kento/Features/Settings/SettingsView.swift`, add "Export Subscriptions (OPML)" and "Export Library (JSON)" that export in a detached task wrapped in `ProcessInfo.performExpiringActivity` and present `ShareLink` (contracts/backup-ui.md); smoke-test both on the iPhone Simulator (verified 2026-12-31 by `./scripts/ui-checks.sh` on the "kento restore checks" iPhone Simulator, iOS 26.5: `ExportUITests` shared and saved both files to Files)

**Checkpoint**: All five stories pass independently.

---

## Phase 8: Polish & Cross-Cutting Concerns

- [x] T048 [P] Write `crates/kento-uniffi/tests/restore_scale.rs` (`#[ignore]`): generate 20,000 items, 500 feeds, 5,000 highlights; time and report peak memory for plain and protected backup, prepare, commit with undo, and undo; run `cargo test -p kento-uniffi --release --all-features --test restore_scale -- --ignored --nocapture` and record the numbers in the plan (SC-003; device part Blocked until #248) (verified: restore_scale passed on the dev Mac (release): prepare 10.3 s, commit with copy 5.9 s, undo 4.0 s, backup 1.1 s; peak RSS of the test binary 161 MB (/usr/bin/time -l); device part Blocked: #248)
- [ ] T049 Run quickstart.md §4 step 7 (VoiceOver, largest Dynamic Type) over the backup, restore, and undo flows; fix labels in `apps/ios/Kento/Features/Settings/RestoreFlow.swift` and `SettingsView.swift` (N-07) — largest Dynamic Type done 2026-12-31 (`AccessibilityUITests` with Xcode's accessibility audit; fixed the undo and remove confirmations, which cut off their warning, the truncated sheet titles, and the raw backup date); **Blocked**: the VoiceOver pass needs a person
- [x] T050 Run `cargo fmt --all --check`, `cargo clippy --all-features --all-targets -- -D warnings`, `cargo test --all-features`, `(cd apps/ios/KentoKit && swift test)`, `./scripts/smoke-macos.sh`, and the `xcodebuild` app build; also `cargo check -p kento-cli -p kento-server --all-features` to confirm the `BackupError` change keeps the dormant callers compiling (not a CI gate) (verified: cargo fmt --all --check OK; cargo clippy --all-features --all-targets -D warnings clean; cargo test --all-features 706 passed, 0 failed, 1 ignored (restore_scale); swift test 43 passed; ./scripts/smoke-macos.sh OK; xcodebuild iOS Simulator BUILD SUCCEEDED; cargo check -p kento-cli -p kento-server --all-features --all-targets clean)
- [x] T051 Review that no FFI backup, restore, undo, or export call runs on the main actor, and that no log or error detail contains content, titles, URLs, or passphrases (FR-012, spec Privacy) (verified: reviewed RestoreFlow.swift: prepare/commit/undo/backup/export run via BackupController.background (detached, expiring activity); only previousLibrary/removePreviousLibrary/isSyncConfigured/preview/cancel stay on the main actor (small, no restore work); no new logging; error details carry no content or passphrases)

---

## Phase 9: Verification and documentation

- [x] TV01 Fill the plan's Verification table with each command, result, and evidence (verified: plan Verification table filled: each row has a result (Passed or Blocked with reason) and evidence; deviations under Revisions)
- [x] TV02 Update directly related documentation and the changelog's Unreleased section: `CHANGELOG.md` (safe restore with preview and undo; passphrase backups; OPML/JSON export; schema version 17 — backups from this build need it), AGENTS.md "What exists today" (remove "restore is not yet safe against a bad archive"), `crates/kento-storage/src/backup.rs` module docs, `apps/ios/README.md` if it describes backup (verified: CHANGELOG Unreleased (Added x2, Changed x1, Fixed x1), AGENTS.md What exists today, apps/ios/README.md updated)
- [x] TV03 Update the release contract or issue checklists only as far as the evidence supports: propose `docs/release-alpha.md` R-12 wording changes ("today it resets first") and the #252 checklist ticks to the maintainer; don't edit the issue (verified: R-12 wording and #252 checklist ticks proposed to the maintainer in the implementation report; issue and release contract not edited)

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)** → **Foundational (Phase 2)** → user stories → **Polish** → **Verification**
- Bindings: every Swift task depends on the preceding `./scripts/build-ios.sh` task in its phase.

### User Story Dependencies

- **US1 (P1)**: after Phase 2. MVP.
- **US2 (P1)**: after US1 (needs `prepare_restore` and `commit`).
- **US3 (P2)**: after Phase 2 for export (T029–T032); T033 needs US1's `RestoreFlow.swift`.
- **US5 (P2)**: after US1 (extends commit, recovery, and `RestoreFlow.swift`).
- **US4 (P3)**: after Phase 2 only; independent of the restore stories.
- External: Mac checks need #248; the empty-backup relaunch check needs #247.

### Within Each User Story

- Tests first and failing, then storage, then FFI, then bindings, then Swift, then manual
  checks.

### Parallel Opportunities

- Phase 2: T004, T006, T008 (test files) in parallel; T014 (Swift) alongside any Rust task.
- US1: T016 and T017 in parallel.
- US5: T035 and T036 in parallel.
- US4 can run alongside US3 or US5 (different files) once Phase 2 is done; T045 in parallel
  with other stories' tests.
- T048 can start any time after US5.

---

## Parallel Example: User Story 1

```text
Task: "Write restore_safety.rs (T016) in crates/kento-uniffi/tests/restore_safety.rs"
Task: "Write restore_faults.rs (T017) in crates/kento-uniffi/tests/restore_faults.rs"
```

---

## Implementation Strategy

### MVP First (User Story 1 Only)

1. Phases 1 and 2.
2. Phase 3 (US1): safe, confirmed restore on iPhone.
3. **Stop and validate**: T016, T017, and quickstart §4 steps 3–6. This alone closes the
   data-loss bug.

### Incremental Delivery

1. US1 → US2 → US3 → US5 → US4, validating each checkpoint.
2. Each story can be its own PR against #252 if the maintainer prefers smaller reviews.

---

## Notes

- [P] tasks touch different files and have no unfinished dependencies.
- Follow AGENTS.md "Git policy": agents never commit; the maintainer decides when to commit.
- Stop at any checkpoint to validate a story on its own.

## Completion rules

- Tick a task only after its check passes, and note the evidence on the task
  line, for example `- [x] T012 … (verified: cargo test -p core passed)`.
- If the implementation contradicts the plan, stop and propose a revision for
  the plan's "Revisions" section instead of changing the design silently.
- Follow the repository's Git policy; don't commit unless `AGENTS.md` allows
  it.
