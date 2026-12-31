# Implementation Plan: Safe restore and backup on iPhone and Mac

**Branch**: `001-safe-restore-backup` (spec directory; agents create no branch) | **Date**: 2026-12-14 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/001-safe-restore-backup/spec.md` (Accepted
2026-12-14; D1: A, D2: A, D3: B)

## Summary

Make restore safe and undoable, and complete backup and export in the app (R-12, #252).
A restore is split into **prepare**, which validates the whole backup by writing it into a
separate staged database, and **commit**, which replaces the live library from the staged copy
in **one SQLite transaction**. Before the replace, a compact copy of the live library is kept
for **one undo**, which uses the same transaction. A new local-only table records which restore
produced the library, so recovery after a crash is decided automatically. Restore and undo
leave sync unenrolled. The app gains passphrase-protected backups (existing container), OPML
and JSON export, a preview and confirmation, and multiplatform Save to Files and share
controls. Design detail: [research.md](research.md), [data-model.md](data-model.md),
[contracts/](contracts/), and draft [ADR-035](../../docs/adr/035-atomic-library-restore-and-undo.md).

## Technical Context

**Language/Version**: Rust 2024 edition, MSRV 1.95 (`Cargo.toml`); Swift 6 / SwiftUI,
iOS 26 and macOS 26 (OD-1)

**Primary Dependencies**: `rusqlite` 0.43 (bundled SQLite; no new features), `zip`,
`kento-crypto` (Argon2id + XChaCha20-Poly1305, existing container), UniFFI 0.33. New
dependency edges: `kento-uniffi` → `kento-feed`, `kento-export` (both active, Apache-2.0).

**Storage**: On-device SQLite in WAL mode at `<App Group>/Library/Application Support/kento/kento.db`
(ADR-020), plus new `previous/` and `restore-staging/` directories next to it. Migration V17
adds `local_library_state`.

**Testing**: `cargo test --all-features` (CI, including the new `fault-injection` feature),
`swift test` in `apps/ios/KentoKit`, `./scripts/smoke-macos.sh`, `xcodebuild` app build, and
manual app checks in [quickstart.md](quickstart.md). The app has no XCTest target.

**Target Platform**: iPhone (iOS 26) now; Mac (macOS 26) through the multiplatform target
from #248.

**Project Type**: Mobile and desktop app on a shared Rust core (UniFFI).

**Performance Goals**: SC-003: back up, restore, and undo the alpha-size library (20,000
items, 500 feeds, 5,000 highlights) without the app becoming unresponsive or being
terminated. Scale numbers are recorded from `restore_scale`.

**Constraints**: Offline (N-02); no panics across the FFI and the database lock held only by
the library's owner (N-08); accessible UI (N-07); the share extension never opens the database
(ADR-021); `kento-core` stays I/O-free (ADR-001).

**Scale/Scope**: One user, two devices; about 8 Rust files, 4 Swift files, 1 migration, 6
test files.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle (constitution / AGENTS.md section) | Check | Pre-research | Post-design |
| --- | --- | --- | --- |
| I. AGENTS.md governs | Plan follows AGENTS.md; no conflicts found | Pass | Pass |
| II. Product truth and scope | Serves R-12 (J11) and OD-2; constrained by N-02, N-07, N-08; nothing from "Explicitly not in the alpha" | Pass | Pass |
| III. Approval gates | Spec accepted 2026-12-14; this plan awaits acceptance; implementation not authorized | Pass | Pass |
| IV. Evidence over claims | Verification table names a command or procedure per FR and SC; device and Mac rows marked blocked | Pass | Pass |
| V. Git and tracker boundaries | No branches, commits, PRs, or issue edits | Pass | Pass |
| VI. Specs are not releases | Implementation adds `Unreleased` entries only; V17 noted for release notes | Pass | Pass |
| Architecture: zero-I/O core | All file and SQLite work in `kento-storage` and `kento-uniffi`; nothing in `kento-core` | Pass | Pass |
| Architecture: Rust core, Swift glue | Validation, replace, recovery, and sync clearing in Rust; Swift does UI, file pickers, free space, backup exclusion | Pass | Pass |
| Architecture: local-first | Every step works offline without an Apple ID | Pass | Pass |
| Conventions: errors, FFI | `thiserror` `BackupError` in storage; typed `RestoreError` at the FFI (ADR-019); no panics | Pass | Pass |
| Conventions: Apple project | No new targets; `project.yml` unchanged unless the file-type declaration needs it | Pass | Pass |
| Conventions: licensing | New edges are Apache crates into an Apache crate | Pass | Pass |
| CI and branch protection | No workflow change; new tests run in the existing `CI` jobs; `ios.yml` path filters already cover the touched paths | Pass | Pass |
| ADRs | Lasting trade-offs recorded as ADR-035 (Accepted 2026-12-14), amending ADR-020 | Pass | Pass |

No violations; Complexity Tracking is empty.

## Project Structure

### Documentation (this feature)

```text
specs/001-safe-restore-backup/
├── spec.md
├── plan.md              # this file
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── uniffi-backup.md
│   └── backup-ui.md
├── checklists/requirements.md
└── tasks.md             # /speckit-tasks (not created yet)
```

### Source Code (repository root)

```text
crates/kento-storage/
├── migrations/V17__local_library_state.sql      # new
├── src/backup.rs                                # BackupError; highlights count; staging helpers
├── src/restore.rs                               # new: table lists, stage, replace, previous copy, recovery
├── src/db.rs                                    # replace_from_attached(); local_library_state accessors
├── Cargo.toml                                   # `fault-injection` feature
├── src/fault.rs                                 # new: test-only abort points (`fault-injection`)
└── tests/{backup_errors.rs, restore_tables.rs, local_library_state.rs}  # new

crates/kento-uniffi/
├── src/lib.rs                                   # Library.path; PendingRestore; new methods; remove restore_backup
├── src/export.rs                                # new: OPML and JSON assembly
├── Cargo.toml                                   # + kento-feed, kento-export; `fault-injection` passthrough
└── tests/{restore_safety, restore_faults, restore_undo, restore_scale, export_formats}.rs  # new
    tests/backup_roundtrip.rs                    # moves to prepare + commit

apps/ios/
├── Kento/App/StorageLocation.swift              # create and exclude previous/ and restore-staging/
├── Kento/App/AppEnvironment.swift               # pause capture finalizing during restore
├── Kento/Features/Settings/SettingsView.swift   # flows in contracts/backup-ui.md; fileExporter, ShareLink
├── Kento/Features/Settings/RestoreFlow.swift    # new: prepare → passphrase → preview → commit; undo
└── KentoKit/Tests/KentoKitTests/KentoKitTests.swift  # binding smoke for new calls
```

**Structure Decision**: Existing monorepo layout. Restore logic is a new `restore` module in
`kento-storage`, beside `backup`; the FFI wraps it in `kento-uniffi`; Settings gets one new
Swift file for the flow.

## Complexity Tracking

None.

## Architecture decisions

- [ADR-035: Atomic Library Restore and One-Step Undo](../../docs/adr/035-atomic-library-restore-and-undo.md)
  (Accepted 2026-12-14): stage, then replace in one transaction; one previous copy for undo; a local
  `restore_id` marker for recovery; restore and undo clear sync enrollment; new directories
  excluded from device backup. Amends ADR-020.

## Data, security, and recovery design *(mandatory)*

- **Migrations and compatibility**: Migration V17 adds `local_library_state` (local-only,
  not synced, not in backups). The schema version goes from 16 to 17, so backups made by this
  build are refused by older builds with "made by a newer version"; release notes must say so.
  The backup archive and the encrypted container (version 1) are unchanged, and all older
  archives still restore. Rollback: none needed; an older build can't open a V17 database,
  as for any migration.
- **Failure and interruption handling**:

  | Boundary | State left behind | Recovery on next open |
  | --- | --- | --- |
  | Prepare fails or is cancelled | Live library untouched; staged file maybe present | Staged file deleted |
  | Killed after prepare, before confirm | Same | Same |
  | Killed while writing the previous copy | Pending copy partial | Pending deleted (id doesn't match) |
  | Killed inside the replace transaction | SQLite rolls back: original | Pending deleted |
  | Killed after commit, before rename | Library restored; pending complete | Pending promoted to previous |
  | Killed inside the undo transaction | Rolled back: restored library; previous kept | Nothing; undo still offered |
  | Killed after undo commit, before delete | Library = previous contents | Previous deleted (stale) |
  | Out of space at any step | `InsufficientSpace`; transaction rolled back | As above |
  | Export fails | Only `*.partial` | Deleted on failure; never offered |

- **Security boundaries**: Passphrases cross the FFI as strings, are used to derive the key
  (Argon2id), and are never stored, logged, or put in error details. Wrong passphrase and
  tamper both fail authentication; no plaintext fallback. Staged and previous copies are
  plaintext SQLite like the live library, in the same App Group directory, protected by iOS
  data protection; they are excluded from device backup. No key material is in backups or
  copies (ADR-024). Error `detail` strings carry no library content.
- **Unchanged guarantees**: The backup format and its cross-client round trip (CLI ↔ app);
  the share extension never opens the database and captures are deleted only after ingest;
  page snapshots stay out of backups; the migration history table is never replaced;
  `kento-core` stays I/O-free. Cached page snapshots stay valid for a kept previous library:
  nothing deletes blobs today and the app doesn't yet store them; when #251 adds blob
  storage, any cleanup must treat blobs referenced by `previous/kento.previous.db` as in use.

## Verification *(mandatory)*

| Criterion | Command or procedure | Result | Evidence |
| --- | --- | --- | --- |
| FR-001 | `cargo test -p kento-uniffi --all-features --test restore_safety` (`prepare_does_not_touch_library_*`: the library dump is equal before and after prepare and after cancel) | Passed | `restore_safety` (14 passed): `prepare_does_not_touch_library_then_cancel`, `…_then_drop` |
| FR-002 | `cargo test -p kento-uniffi --all-features --test restore_faults` (abort inside the replace transaction) | Passed | `restore_faults` (8 passed): `killed_inside_replace_keeps_original`; child must die by signal at the stage |
| FR-003 | `restore_faults` (every stage: reopen, then assert either-or and no `restore-staging/` or stale files) | Passed | `restore_faults` all stages reopen to one allowed outcome with `restore-staging/` empty; `recovery_keeps_the_staging_directory` |
| FR-004 | `restore_safety::preview_counts_match_archive`; quickstart §4 step 4 (preview and confirmation on Simulator) | Passed (Rust and Simulator) | `preview_counts_match_archive`; `BackupRestoreUITests.testRestoreShowsAPreviewAndCanBeUndone`: the preview lists the backup's counts (2 items, 1 highlight, 1 note, 1 feed, 1 review card) and replaces only after Replace Library (`./scripts/ui-checks.sh` on the "kento restore checks" iPhone Simulator (iOS 26.5), 2026-12-31) |
| FR-005 | `cargo test -p kento-storage --all-features --test backup_errors` (one test per `BackupError` case); `restore_safety::refusals_leave_library_unchanged`; quickstart §4 step 3 | Passed (Rust and Simulator) | `backup_errors` (11) + `backup::tests::full_database_reports_insufficient_space`; `refusals_leave_library_unchanged`, `missing_file_is_an_io_error`; `testRefusedBackupsLeaveTheLibraryUnchanged`: not a backup, a foreign ZIP, truncated, a missing entry, and a newer version each show their message and leave the library unchanged (`./scripts/ui-checks.sh` on the "kento restore checks" iPhone Simulator (iOS 26.5), 2026-12-31). Step 3a (iCloud Drive file not yet downloaded) needs a signed device with iCloud: #248 |
| FR-006 | `backup_roundtrip` plus `restore_safety::restores_every_record_kind` (items, extracted text, highlights, notes, tags, nested collections, feeds and folders, rules, review cards and logs) | Passed | `restores_every_record_kind`: every backup table non-empty in the fixture and equal after restore |
| FR-007 | Covered by the Rust tests (no network or keychain); quickstart §4 step 8 in airplane mode | Passed (Rust and Simulator); airplane mode Blocked: not available on the Simulator | Rust tests use no network or keychain; `testCleanInstallRestoresEveryRecordKind` restores on a fresh install with no account or key (`./scripts/ui-checks.sh` on the "kento restore checks" iPhone Simulator (iOS 26.5), 2026-12-31); the airplane-mode run moves to the signed device (#248) |
| FR-008 | `cargo test -p kento-uniffi --all-features --test backup_roundtrip` (CLI ↔ FFI); iPhone ↔ Mac by procedure | Passed (CLI ↔ app); Mac part Blocked: needs #248 | `backup_roundtrip` (2 passed) |
| FR-009 | Quickstart §4 step 1 on iPhone Simulator; on Mac after #248 | Passed on iPhone Simulator; Mac Blocked: needs #248 | `testBackUpPlainAndProtectedThenRestoreEach`: plain and protected backups saved to Files through `fileExporter`, then each restored (`./scripts/ui-checks.sh` on the "kento restore checks" iPhone Simulator (iOS 26.5), 2026-12-31) |
| FR-010 | `restore_safety::protected_backup_requires_passphrase`, `…_wrong_passphrase_refused`; quickstart §4 step 2 | Passed | `protected_backup_requires_passphrase`, `protected_backup_wrong_passphrase_refused`; KentoKit `testProtectedBackupNeedsPassphraseAndRefusalsAreTyped` |
| FR-011 | `restore_safety::failed_export_leaves_no_file` (unwritable destination) | Passed | `failed_export_leaves_no_file`, `export_is_atomic_and_protectable`, `export_formats::failed_export_leaves_no_file` |
| FR-012 | Quickstart §4 steps 1 and 4: progress shown and the UI responds during prepare; code review that no FFI backup call runs on the main actor | Passed (code review and Simulator) | T051 review: all restore/backup/export work runs off the main actor in an expiring activity; blocking overlay during commit/undo; the UI checks drive every flow without a stall (`./scripts/ui-checks.sh` on the "kento restore checks" iPhone Simulator (iOS 26.5), 2026-12-31) |
| FR-013 | Quickstart §4 step 6 | Passed (Simulator) | `testPageSharedDuringARestoreLandsOnceInTheRestoredLibrary`: a page shared from Safari to kento while the preview is open lands once, in the restored library (3 documents after restoring 2) (`./scripts/ui-checks.sh` on the "kento restore checks" iPhone Simulator (iOS 26.5), 2026-12-31) |
| FR-014 | `restore_safety::restore_clears_sync_state`; `restore_undo::restore_and_undo_clear_sync_state` (sync tables empty; `is_sync_configured()` false) | Passed | `restore_clears_sync_state`, `restore_and_undo_clear_sync_state` (mutation-checked) |
| FR-015 | `cargo test -p kento-uniffi --all-features --test export_formats` (OPML parses back with `kento_feed::parse_opml` with folders; JSON has `schema_version` 1 and validates against `docs/export-format.md` fields) | Passed (Rust and Simulator) | `export_formats` (3 passed); KentoKit `testOpmlAndJsonExport`; `ExportUITests`: OPML and JSON offered through the share sheet and saved to Files (`./scripts/ui-checks.sh` on the "kento restore checks" iPhone Simulator (iOS 26.5), 2026-12-31) |
| FR-016 | `restore_undo::undo_restores_previous_library`, `…_second_restore_replaces_previous` | Passed | `undo_restores_previous_library`, `second_restore_replaces_previous`, `undo_survives_reopening_the_library` |
| FR-017 | `restore_faults` undo stages; quickstart §4 step 4 (confirmation text) | Passed (Rust and Simulator) | `killed_inside_undo_keeps_restore_and_undo`, `killed_after_undo_commit_finishes_undo`; the undo confirmation shows the replaced date and the lost-changes warning (`testRestoreShowsAPreviewAndCanBeUndone`, `./scripts/ui-checks.sh` on the "kento restore checks" iPhone Simulator (iOS 26.5), 2026-12-31) |
| FR-018 | `restore_undo::remove_previous_ends_undo` | Passed | `remove_previous_ends_undo`, `previous_library_reports_replaced_at_and_size` |
| FR-019 | `restore_undo::commit_without_previous_keeps_no_copy`; quickstart §4 with a low-space condition simulated by a debug override of the free-space check | Passed (Rust and Simulator) | `commit_without_previous_keeps_no_copy`; `testLowSpaceRestoresWithoutUndo` with `-KentoForceNoRoomForUndo YES`: only Restore Without Undo is offered, and no undo afterwards (`./scripts/ui-checks.sh` on the "kento restore checks" iPhone Simulator (iOS 26.5), 2026-12-31) |
| SC-001 | `restore_faults` + `restore_safety` refusal tests, all passing in CI | Passed | `restore_faults` 8/8 and the refusal tests, under `cargo test --all-features` (706 passed, 0 failed) |
| SC-002 | `restore_safety::restores_every_record_kind`; quickstart §4 step 8 on iPhone; on Mac after #248 | Passed (Rust and iPhone Simulator); Mac and signed device Blocked: needs #248 | `restores_every_record_kind`; `testCleanInstallRestoresEveryRecordKind`: a fresh install restores the inbox item, saved bookmark, highlight, and review state (`./scripts/ui-checks.sh` on the "kento restore checks" iPhone Simulator (iOS 26.5), 2026-12-31) |
| SC-003 | `cargo test -p kento-uniffi --release --all-features --test restore_scale -- --ignored --nocapture` (record times and peak memory); on the owner's signed devices | Passed on the dev Mac; devices Blocked: needs #248 | release run: build 4.1 s; backup 1.1 s; prepare 10.3 s; commit with copy 5.9 s; undo 4.0 s; peak RSS 161 MB (test binary, `/usr/bin/time -l`); library 183 MB, backup 1.9 MB (synthetic text compresses well) |
| SC-004 | `restore_safety::protected_backup_wrong_passphrase_refused` | Passed | `protected_backup_wrong_passphrase_refused`, `backup_errors::wrong_passphrase_is_refused` |
| SC-005 | Owner performs J11 on a signed device | Blocked: needs signed builds (#248) | |
| SC-006 | `restore_undo` + `restore_faults` undo stages | Passed | `restore_undo` 9/9 + undo fault stages |
| Table coverage | `cargo test -p kento-storage --all-features --test restore_tables` (every table is on a list) | Passed | `restore_tables` 1 passed |
| US2 scenario 2 (page snapshot fetched again online) | Open a restored item online and confirm the page snapshot is fetched | Blocked: needs #251 (fetch saved pages) | |
| Empty backup relaunch | Restore an empty backup, relaunch: library stays empty | Passed | #247 stops seeding; `testRestoringAnEmptyBackupStaysEmptyAfterRelaunch` (`./scripts/ui-checks.sh` on the "kento restore checks" iPhone Simulator (iOS 26.5), 2026-12-31) |
| N-07 | Quickstart §4 step 7 | Largest Dynamic Type: Passed; VoiceOver Blocked: needs a pass by hand | `AccessibilityUITests` at Accessibility XXXL with Xcode's accessibility audit on Settings, Back Up, the restore preview, Settings with undo, and the undo confirmation: no clipped text, missing labels, or small hit areas in kento's views. Fixed on the way: the undo and remove confirmations are alerts (the dialog's popover cut off the warning), the sheet titles are inline, and the preview's date is formatted. Left for review: system bar buttons and alert titles that iOS caps (Large Content Viewer) (`./scripts/ui-checks.sh` on the "kento restore checks" iPhone Simulator (iOS 26.5), 2026-12-31) |
| CI and app build | `cargo fmt --all --check`; `cargo clippy --all-features --all-targets -- -D warnings`; `cargo test --all-features`; `(cd apps/ios/KentoKit && swift test)`; `./scripts/smoke-macos.sh`; `xcodebuild … build` | Passed | fmt OK; clippy clean; `cargo test --all-features` 706 passed, 0 failed, 1 ignored; `swift test` 43 passed; `smoke-macos.sh` OK; `xcodebuild` iOS Simulator BUILD SUCCEEDED; app launched on iOS 26.5 Simulator with `previous/` and `restore-staging/` excluded from backup |

## Revisions

- **2026-12-14, from `/speckit-analyze`, applied with the maintainer's go-ahead**:
  - FR-012 is met by a progress view that keeps the interface drawing and animating. During
    commit and undo that view blocks other screens (contracts/backup-ui.md), because the
    database lock is held; this is not a freeze.
  - Backup and restore can't run at the same time; each disables the other's controls
    (contracts/backup-ui.md).
  - Added: the page-snapshot guarantee under "Unchanged guarantees"; a blocked Verification
    row for US2 scenario 2; the US1 sync test in the FR-014 row; `fault.rs` and
    `local_library_state.rs` in the Project Structure; the iCloud Drive download step
    (quickstart.md §4 step 3a).
- **2026-12-14, implementation deviations** (recorded for review; no design change):
  - The FFI restore surface lives in new modules `crates/kento-uniffi/src/restore.rs` and
    `src/export.rs` instead of growing `lib.rs`.
  - The US5 Rust code was written with US1, because `restore_faults.rs` covers both; its tests
    were written after the code and mutation-checked (removing the copy's sync clearing or the
    live marker clearing each fails a test).
  - Recovery empties `restore-staging/` instead of deleting it: deleting it lost the app's
    device-backup exclusion (found on the Simulator; regression test added).
  - Reading a kept copy opens it with `Database::open`, which migrates it, so an undo after an
    app update still matches the live schema.
  - `AppEnvironment` also waits for an in-flight capture drain before a restore starts (FR-013).
  - `BackupError` has a `Storage` case for library read failures; the FFI maps it to `Io`.
  - `local_library_state` "not synced" is by construction (not a sync entity class); the planned
    settings-table assertion was dropped because no public query exists.

- **2026-12-31, by-hand checks automated (#276)**: the quickstart §4 Simulator checks run as
  `KentoUITests` (`./scripts/ui-checks.sh`), which picks backups generated by
  `crates/kento-uniffi/tests/ui_fixtures.rs` from the Files app. They found and fixed: the
  preview showed the backup's raw timestamp (fractional seconds weren't parsed); at the largest
  text size the undo and remove confirmation dialogs cut off their warning (now alerts); and the
  sheets' large titles were truncated (now inline). Step 3a and the airplane-mode run need a
  signed device (#248); VoiceOver still needs a pass by hand.

## Approval

| Date | Gate | Decision |
| --- | --- | --- |
| 2026-12-14 | Plan | Accepted by the maintainer, with ADR-035 accepted. Tasks not yet requested; implementation not authorized. |
| 2026-12-14 | Tasks | Accepted by the maintainer. |
| 2026-12-14 | Implementation | Authorized by the maintainer for the full task list (T001–T051, TV01–TV03). |
