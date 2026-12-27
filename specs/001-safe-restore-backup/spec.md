# Feature Specification: Safe restore and backup on iPhone and Mac

**Feature Branch**: `001-safe-restore-backup` (spec directory; agents create no branch)

**Created**: 2026-12-14

**Status**: Accepted (D1 replaced 2026-12-26 by
[ADR-036](../../docs/adr/036-adopt-shared-kafkade-vault-format.md); see [D1](#d1-offer-passphrase-protected-backups-in-the-alpha-od-2))

**Input**: User description: "Start with #252: fix(ios): safe restore and backup on iPhone and Mac (R-12, OD-2)"

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A failed restore never costs the library (Priority: P1)

The reader picks a backup file to restore. Whatever is wrong with that file (not a kento
backup, damaged, made by a newer kento, wrong passphrase) or whatever happens during the
restore (the app is closed, the device runs out of space, the system terminates the app), the
library they had before is still there, unchanged, the next time they look.

**Why this priority**: Today a bad archive empties the library. That is data loss in the one
feature meant to prevent it, and it blocks the alpha's release gate ("no open bug that loses
data").

**Independent Test**: Seed a library, attempt restores from a set of bad archives and with an
interruption injected at each stage, then confirm the library's items, highlights, notes,
tags, collections, subscriptions, and review state are identical to before.

**Acceptance Scenarios**:

1. **Given** a library with content, **When** the reader restores a file that is not a kento
   backup or is damaged, **Then** the restore is refused with a message saying why, and the
   library is unchanged.
2. **Given** a library with content, **When** the reader restores a backup made by a newer
   kento (unsupported version), **Then** the restore is refused with a message to update
   kento, and the library is unchanged.
3. **Given** a library with content, **When** the restore is interrupted at any point (app
   terminated, device restarted, storage full), **Then** on next launch the library is either
   exactly the original or exactly the restored backup, never empty or partly restored.
4. **Given** a valid backup, **When** the reader chooses to restore, **Then** before anything
   is replaced they see what the backup contains (when it was made, and counts of items,
   highlights, feeds) and must confirm that it replaces the current library.

---

### User Story 2 - Restore a backup onto a fresh device (Priority: P1)

The reader installs kento on a clean iPhone or Mac, restores a backup they saved to Files,
and gets their library back without network access or an Apple ID.

**Why this priority**: This is journey J11 and one of the release gate's required
recoveries ("an offline backup restore has succeeded at least once").

**Independent Test**: Back up a seeded library, restore it on a clean install in airplane
mode, and compare every recovered record with the source.

**Acceptance Scenarios**:

1. **Given** a backup of a library with items, extracted text, highlights, notes, tags,
   nested collections, feed subscriptions with folders, and review cards with history,
   **When** it is restored on a clean install, **Then** all of these are present and equal to
   the source, and review cards keep their schedule.
2. **Given** a restored library, **When** the reader opens an item whose original page
   snapshot is not in the backup, **Then** the extracted text reads normally offline, and the
   page snapshot is fetched again when the network is available.
3. **Given** a backup made on iPhone, **When** it is restored on Mac (or the reverse), **Then**
   the result is the same.

---

### User Story 3 - Back up to Files, optionally with a passphrase (Priority: P2)

The reader saves a backup of their whole library to Files (or any share destination) and,
if they choose, protects it with a passphrase so the file is unreadable without it.

**Why this priority**: Restore is only as good as the backups people make. A backup holds the
whole private library, so a passphrase option matters once it leaves the device (OD-2).

**Independent Test**: Make a plain and a passphrase-protected backup; restore each; confirm a
wrong passphrase is rejected without touching the library.

**Acceptance Scenarios**:

1. **Given** a library, **When** the reader makes a backup without a passphrase, **Then** a
   single file is saved where they choose, named with the date.
2. **Given** a library, **When** the reader makes a backup with a passphrase (entered twice),
   **Then** the saved file cannot be read without that passphrase.
3. **Given** a passphrase-protected backup, **When** the reader restores it, **Then** they are
   asked for the passphrase; a wrong one is rejected with a clear message and the library is
   unchanged; the right one proceeds to the preview and confirmation of Story 1.
4. **Given** a backup is being written, **When** it fails or is interrupted, **Then** no
   incomplete file is offered for saving, and the reader is told it failed.

---

### User Story 4 - Export subscriptions and library in open formats (Priority: P3)

The reader exports their feed subscriptions as OPML and their library as JSON through the
share sheet, to use them in other tools.

**Why this priority**: Part of R-12 and the data-ownership promise, but no data is at risk
without it.

**Independent Test**: Export OPML and JSON from a seeded library and validate them against
the formats in `docs/export-format.md` and a third-party feed reader's OPML import.

**Acceptance Scenarios**:

1. **Given** subscriptions in folders, **When** the reader exports OPML, **Then** the file
   lists every subscription with its folder.
2. **Given** a library, **When** the reader exports JSON, **Then** the file follows the
   published export schema and its version.

---

### User Story 5 - Undo the last restore (Priority: P2)

The reader restored the wrong backup, or an older one than they meant to. They can put back
the library they had just before that restore, exactly as it was (D3).

**Why this priority**: The confirmation in Story 1 prevents most mistakes, but a restore
replaces everything; one level of undo makes a wrong choice recoverable.

**Independent Test**: Seed library A, restore backup B, undo, and confirm the library is
record-for-record A; then confirm the undo is no longer offered.

**Acceptance Scenarios**:

1. **Given** a restore has replaced library A, **When** the reader chooses to undo it,
   **Then** they are told when A was replaced and that changes made since the restore will be
   lost, and must confirm.
2. **Given** the reader confirms the undo, **When** it completes, **Then** the library is
   exactly A, and the undo is no longer offered.
3. **Given** an undo is interrupted at any point, **When** the app next launches, **Then** the
   library is either exactly A or exactly the restored library, never empty or mixed.
4. **Given** a second restore replaces the library, **When** the reader looks for undo,
   **Then** it puts back the library from just before the second restore; the earlier one is
   gone.
5. **Given** a kept previous library, **When** the reader removes it, **Then** its storage is
   freed and undo is no longer offered.

---

### Edge Cases

- The backup file lives in iCloud Drive and is not yet downloaded, or access to it is revoked
  mid-read.
- The device has too little free space to hold both the current library and the restored one
  while the restore runs.
- The backup was made by an older kento with fewer tables (older archives must still restore).
- The backup is valid but empty.
- The reader backgrounds the app, or locks the device, during backup or restore.
- The library is enrolled in sync when a restore is requested (see D2).
- The share extension stages new captures while a restore is running; they must not be lost or
  applied to the library being replaced.
- A restore is requested while another restore or a backup is already running.
- The same backup is restored twice in a row.
- The reader edits the restored library (or new captures arrive) and then undoes the restore.
- There is room for the restore but not for also keeping the previous library.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The app MUST fully read and validate a backup (recognised format, supported
  version, complete and well-formed contents, correct passphrase if protected) before changing
  anything in the current library.
- **FR-002**: Replacing the library with a restored backup MUST be all-or-nothing: after any
  failure or interruption the library MUST be either the original or the complete restore.
- **FR-003**: On launch after an interrupted restore, the app MUST finish or roll back the
  restore automatically, without asking the reader, and leave no leftover partial copies.
- **FR-004**: Before replacing the library, the app MUST show what the backup contains (date
  made, counts of items, highlights, notes, feeds, review cards) and require explicit
  confirmation that the current library will be replaced.
- **FR-005**: A refused restore MUST say why in plain language (not a kento backup, damaged,
  made by a newer kento, wrong passphrase, not enough space) and MUST NOT change the library.
- **FR-006**: A restore MUST recover items, extracted text, highlights, notes, tags,
  collections (with nesting and order), feed subscriptions (with folders), content rules, and
  review cards with their logs. Page snapshots are not in backups and MUST be refetched on
  demand.
- **FR-007**: Restore MUST work offline and without an Apple ID or iCloud.
- **FR-008**: Backups made on iPhone MUST restore on Mac and the reverse, and backups made by
  the developer CLI MUST restore in the app (one shared format).
  *From kafkade-core's Phase 2, that one format is the shared kafkade backup file, for the app
  and the CLI alike (ADR-036 D-08).*
- **FR-009**: The reader MUST be able to save a backup to Files or any share destination on
  iPhone and Mac.
- **FR-010**: The reader MUST be able to protect a backup with a passphrase, entered twice;
  backups are plain unless the reader chooses a passphrase (D1). Restore MUST detect a
  protected backup and ask for the passphrase.
  *D1 was replaced on 2026-12-26: from kafkade-core's Phase 2, a normal backup is always
  encrypted, and an unencrypted copy is a separate choice with a warning (see D1).*
- **FR-011**: The app MUST NOT offer an incomplete backup file for saving.
- **FR-012**: Backup and restore MUST NOT freeze the interface; the reader sees progress and
  the app stays responsive.
- **FR-013**: Captures staged by the share extension during a restore MUST be kept and
  ingested into the resulting library exactly once.
- **FR-014**: After a restore, or an undo of one, the library MUST NOT be enrolled in sync
  and MUST hold no sync bookkeeping from before (D2). The reader enrols again to sync, and
  sync then treats it as a new local library; restored contents are never sent to another
  device as new edits.
- **FR-015**: The reader MUST be able to export subscriptions as OPML and the library as JSON
  (schema in `docs/export-format.md`) through the share sheet on iPhone and Mac.
- **FR-016**: When a restore completes, the app MUST keep the library it replaced on the
  device, and the reader MUST be able to undo that restore, putting back exactly that library
  (D3). Only the most recently replaced library is kept: a later restore replaces it.
- **FR-017**: Before an undo, the app MUST show when the kept library was replaced and warn
  that changes made since the restore will be lost, and require confirmation. An undo MUST be
  all-or-nothing in the same way as a restore (FR-002, FR-003).
- **FR-018**: The reader MUST be able to see the space a kept library uses and remove it,
  which ends the ability to undo.
- **FR-019**: If there is room to restore but not to also keep the replaced library, the app
  MUST say so before the restore and let the reader proceed without undo or cancel.

### Key Entities

- **Backup archive**: one file holding a snapshot of every library table, with a manifest
  (app, schema version, creation time). Plain, or wrapped in a passphrase-protected container
  with its own version.
- **Library**: the on-device database the app opens at launch; the thing a restore replaces.
- **Restore preview**: what the reader confirms: the archive's date and per-kind counts.
- **Pending restore**: the restored library before it replaces the current one; it must
  either become the library or be discarded, including across a relaunch.
- **Previous library**: the library the last restore replaced, kept on the device for one
  undo until the next restore or until the reader removes it.
- **Sync enrollment**: whether this library is linked to a sync account, and the local sync
  bookkeeping that goes with it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In automated fault-injection runs covering every refused-archive case in FR-005
  and an interruption at each restore stage, 100% of runs leave the original library
  record-for-record identical.
- **SC-002**: A clean-device restore recovers 100% of the record kinds in FR-006 with equal
  contents, on iPhone and on Mac, in airplane mode.
- **SC-003**: Backing up and restoring a library at the alpha's size (20,000 items, 500 feeds,
  5,000 highlights) completes on the owner's devices without the app becoming unresponsive or
  being terminated by the system.
- **SC-004**: A wrong passphrase is rejected in 100% of attempts with the library unchanged.
- **SC-005**: The owner completes the release gate's offline backup restore (J11) on a signed
  device without help.
- **SC-006**: Undoing a restore returns a library record-for-record identical to the one the
  restore replaced, in 100% of automated runs, including runs with an interruption at each
  undo stage.

## Assumptions

- One user, one Apple ID, two devices, and the alpha size limits in `docs/release-alpha.md`.
- The backup format stays the existing shared archive (manifest plus table snapshots) and its
  existing passphrase-protected container; no new format version is needed unless planning
  finds one.
- Page snapshots and other blobs stay out of backups, as R-12 states; refetching them is the
  saved-page fetch work of #251.
- CloudKit sync does not exist yet (#258, #259); D2 sets the rule that sync work must follow.
- A kept previous library has no automatic expiry in the alpha; it lasts until the next
  restore or until the reader removes it (FR-016, FR-018).
- Mac acceptance needs the multiplatform target from #248; until it lands, Mac scenarios are
  verified as blocked, not passed.
- Key material is never in a backup (ADR-024); recovering sync keys is R-17's job, not this
  feature's.

## Traceability *(mandatory)*

- **Release requirements**: R-12 (journey J11), OD-2; constrained by N-02 (local-first), N-07
  (accessibility of the new confirmation and passphrase UI), and N-08 (no panics across the
  FFI; long work does not block the database owner; behaviour on backgrounding).
- **Issue**: #252
- **Related ADRs**: [ADR-020](../../docs/adr/020-mobile-storage-ownership-and-cache-policy.md)
  (mobile storage, §4 backup exclusion), [ADR-019](../../docs/adr/019-uniffi-boundary-and-error-mapping.md)
  (FFI errors), [ADR-024](../../docs/adr/024-device-onboarding-and-key-lifecycle.md) (keys stay
  out of backups), [ADR-022](../../docs/adr/022-sync-protocol-and-envelope-model.md) (sync
  bookkeeping), [ADR-034](../../docs/adr/034-iphone-mac-first-product-direction.md) (alpha
  scope).

## Current behavior and evidence *(mandatory)*

| Surface | Current behavior | Source |
| --- | --- | --- |
| App restore (FFI) | `restore_backup` calls `db.reset()`, which commits, and only then reads the archive, so any later failure leaves an empty library. | `crates/kento-uniffi/src/lib.rs:2017-2023` |
| Storage reset | Deletes all content tables in its own transaction. It does not touch sync tables (`sync_state`, `sync_outbox`, `sync_entity_clock`, `sync_tombstones`, …), so they survive a restore. | `crates/kento-storage/src/db.rs:3359`; `crates/kento-storage/migrations/V13__sync_engine.sql` |
| Storage restore | Reads and parses every entry, checks `manifest.app` and that `schema_version` is not newer, then inserts in one transaction; refuses a non-empty database. Older archives missing later tables restore with defaults. | `crates/kento-storage/src/backup.rs:245-300`; `crates/kento-storage/src/db.rs:3412` |
| Archive contents | Table snapshots for feeds, folders, items (with extracted text), tags, collections, metadata, notes, review cards and logs, rules, and memberships. No blobs or key material. | `crates/kento-storage/src/backup.rs:1-52` |
| Encrypted backup | Argon2id + XChaCha20-Poly1305 container (`KNTBAK`, version 1) exists in storage and is tested, but is not exposed through the FFI or the app. | `crates/kento-storage/src/backup.rs:333-440`; `crates/kento-storage/tests/encrypted_backup.rs` |
| Settings UI | "Restore from Backup…" opens the file picker and restores at once, with no preview or confirmation, synchronously on the main thread. Export writes a temp ZIP and shares it through `UIActivityViewController` (UIKit only, so iOS only). | `apps/ios/Kento/Features/Settings/SettingsView.swift:78-160, 190` |
| OPML and JSON export | Exist in the core crates; not exposed through the FFI or the app. | `crates/kento-uniffi/src/lib.rs` (only `export_backup`) |
| Tests | Round-trip and non-empty refusal in storage; CLI-to-FFI and FFI-to-CLI round trips. No test for a corrupt, unsupported, or interrupted restore over an existing library. | `crates/kento-storage/tests/round_trip.rs:1045, 1247`; `crates/kento-uniffi/tests/backup_roundtrip.rs:56, 83` |

## Data, security, and recovery *(mandatory)*

- **Persisted data and migrations**: No schema change expected. The backup archive and
  encrypted container formats are reused unchanged; if planning needs to change either, it
  bumps that format's own version and keeps reading older versions. The library is replaced
  only as a whole, after validation. The previous library (D3) is a second on-device copy, up
  to doubling library storage; it lives with the library in the app's storage, and cached page
  snapshots it references must stay available while it is kept. Planning decides whether it is
  included in device backups (ADR-020 §4).
- **Encryption, keys, and secrets**: A protected backup is encrypted with a key derived from
  the passphrase; the passphrase is never stored, logged, or shown. A wrong passphrase or
  tampered file fails authentication and is refused; there is no plaintext fallback. Backups
  never contain sync keys (ADR-024).
- **Interruption and recovery**: Termination at any point during a restore or an undo leaves
  either the library from before or the complete result (FR-002, FR-003, FR-017). Export
  failure leaves no partial file offered. Recovery after a refused restore needs no action
  from the reader, and a mistaken restore can be undone once (FR-016).
- **Privacy**: Logs may hold record counts and error kinds, never content, titles, URLs,
  passphrases, or file contents. A plain backup holds the whole library unencrypted, and the
  backup screen says so. A kept previous library is deleted when the reader removes it or
  the next restore replaces it.

## Out of scope

- Including page snapshots or other blobs in backups.
- Automatic or scheduled backups, and iCloud backup of the library.
- Sync enrollment and key recovery flows themselves (R-16, R-17; #259).
- Importers from other services (R-11; #253).
- Restoring a backup selectively or merging it into an existing library.
- More than one level of undo, or undoing anything other than the last restore.
- A Mac-specific layout for Settings beyond what #248 provides.

## Decisions

### D1: Offer passphrase-protected backups in the alpha (OD-2)

- **Options**: A: plain backups by default, with an optional passphrase (OD-2's proposal);
  B: plain backups only for the alpha, add the passphrase later; C: passphrase required.
- **Recommendation**: A. The container already exists and is tested, so the cost is mainly
  the passphrase UI, and a backup in iCloud Drive is otherwise the whole library in plain
  text. C makes a forgotten passphrase lose the backup.
- **Status**: Decided 2026-12-14: A (maintainer).
- **Replaced**: 2026-12-26 (maintainer), by
  [ADR-036](../../docs/adr/036-adopt-shared-kafkade-vault-format.md), when kento adopted the
  shared [kafkade vault format](https://github.com/kafkade/kafkade-core/blob/main/docs/vault-format.md).
  A normal backup is always encrypted: an
  [age file with a passphrase](https://github.com/kafkade/kafkade-core/blob/main/docs/vault-format.md#backup-file)
  (scrypt, 256 MiB) around a restricted tar archive. It replaces kento's own archive and its
  optional passphrase container in the app, in kafkade-core's Phase 2. An unencrypted copy is
  a separate choice: never automatic or the default, never holding keys or codes, and only
  after a warning the reader confirms. D2 and D3 are unchanged. The plan, contracts, and
  tasks record the build under the original D1.

### D2: What a restore does to sync enrollment

- **Options**: A: a restore always leaves the library not enrolled and clears local sync
  bookkeeping; the reader enrols again, and sync treats the restored library as a new local
  library (R-16's "joining a second populated library is refused" applies); B: refuse to
  restore while enrolled, and ask the reader to turn sync off first; C: keep enrollment and
  push the restored state as edits.
- **Recommendation**: A. It is the only option with no hidden sync side effects, it needs no
  sync code that doesn't exist yet, and it gives #259 a clear rule. C risks overwriting the
  other device with an old backup.
- **Status**: Decided 2026-12-14: A (maintainer). Applies to undo as well (FR-014).

### D3: What happens to the replaced library

- **Options**: A: discard it once the restore is complete; B: keep the last replaced library
  on the device so the reader can undo one restore, until the next restore or a time limit.
- **Recommendation**: A for the alpha, with the preview and confirmation (FR-004) as the
  safeguard. B doubles storage and adds UI; revisit if the dogfood run shows a need.
- **Status**: Decided 2026-12-14: B (maintainer), against the recommendation. Captured as
  User Story 5 and FR-016–FR-019; the kept library lasts until the next restore or until the
  reader removes it, with no time limit in the alpha.

## Approval

| Date | Gate | Decision |
| --- | --- | --- |
| 2026-12-14 | Spec | Accepted by the maintainer with D1: A, D2: A, D3: B. Planning not yet requested. |
| 2026-12-26 | D1 | Replaced by the maintainer with the shared vault format's backup rules (ADR-036). |
