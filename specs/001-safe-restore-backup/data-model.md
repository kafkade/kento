# Data model: Safe restore and backup on iPhone and Mac

Phase 1 for [plan.md](plan.md). Decisions are explained in [research.md](research.md).

## Entities

### Backup archive (`BackupArchive`, unchanged format)

The existing shared ZIP of table snapshots plus `manifest.json`
(`crates/kento-storage/src/backup.rs:1-52`), optionally wrapped in the passphrase container
(`KNTBAK`, container version 1). No format change.

| Field | Source | Rule |
| --- | --- | --- |
| `manifest.app` | manifest | Must be `"kento"`, else `NotABackup` |
| `manifest.schema_version` | manifest | Must be ≤ the build's schema version, else `NewerVersion` |
| `manifest.created_at` | manifest | Shown in the preview |
| entries | ZIP | Required entries must parse, else `Damaged`; entries added after the first format default to empty |

### Restore preview (`RestorePreview`, new FFI record)

What the reader confirms (FR-004).

| Field | Type | Notes |
| --- | --- | --- |
| `created_at` | timestamp | From the manifest |
| `schema_version` | integer | From the manifest |
| `encrypted` | bool | Whether the file was passphrase-protected |
| `items`, `highlights`, `notes`, `feeds`, `tags`, `collections`, `review_cards` | integers | Counts from the staged copy; `highlights` is new in `BackupStats` |
| `staged_bytes` | integer | Size of the staged database, for the free-space check (R11) |

### Pending restore (`PendingRestore`, new FFI object)

A validated, staged backup waiting for confirmation. At most one exists per `Library`.

| Field | Notes |
| --- | --- |
| `restore_id` | New UUID, written into the staged database's `local_library_state` |
| staged file | `restore-staging/kento.restore.db` next to `kento.db` |
| `preview` | The restore preview above |

### Previous library (`PreviousLibrary`, new, on disk)

The library the last restore replaced (D3: B).

| Field | Notes |
| --- | --- |
| file | `previous/kento.previous.db`; while being made, `previous/kento.previous.pending.db` |
| `kept_for_restore` | `restore_id` of the restore that replaced it |
| `replaced_at` | When it was replaced, shown before an undo (FR-017) |
| size | Shown in Settings with a Remove action (FR-018) |
| sync tables | Empty (D2) |

### Local library state (`LocalLibraryState`, new table, migration V17)

`local_library_state`: local to this database file. It isn't synced (not an entity class) and
isn't in backups (not in the archive's table list).

| Column | Type | Notes |
| --- | --- | --- |
| `id` | INTEGER PRIMARY KEY CHECK (id = 1) | Single row |
| `restore_id` | TEXT NULL | Set by the restore that produced this library; NULL if never restored |
| `kept_for_restore` | TEXT NULL | Set only in a previous copy |
| `replaced_at` | TEXT NULL | Set only in a previous copy (RFC 3339) |

### Table lists (one source in `kento-storage`)

- **Replaced on restore and undo**: every content, organization, annotation, review, feed,
  rule, settings, FTS, diagnostics, and sync table, plus `local_library_state`. Sync tables
  come from a source whose sync tables are empty, which clears them (D2).
- **Never touched**: the migration history table.
- A guard test fails if `sqlite_master` has a table in neither list (R14).

## State transitions

### Restore

```text
Idle
 └─ prepare(path, passphrase?) ──► refused (library unchanged; staged file deleted)
                                └► PendingRestore(preview)
PendingRestore
 ├─ cancel() ─────────────────────► Idle (staged file deleted)
 └─ commit(keep_previous) ────────► Committing
Committing (database lock held)
 1. if keep_previous: VACUUM INTO previous/…pending.db; clear its sync tables;
    set kept_for_restore = restore_id, replaced_at = now
 2. one transaction: replace all tables from staged (restore_id carried over)
 3. if keep_previous: rename pending → previous/kento.previous.db; else delete any previous
 4. delete staged; drop the in-memory sync session
 └─► Idle (library = restored; undo available iff a previous copy was kept)
```

### Undo

```text
Idle with previous copy (previous.kept_for_restore == library.restore_id)
 └─ undo_last_restore() (database lock held)
    1. one transaction: replace all tables from previous copy
       (library.restore_id becomes the copy's older id, or NULL)
    2. delete previous copy
 └─► Idle (library = previous; no undo)
```

### Recovery on open (`Library::open`, before the first query)

| Found on disk | Condition | Action |
| --- | --- | --- |
| `restore-staging/*` | always | Delete (an unconfirmed or interrupted restore) |
| `previous/…pending.db` | `kept_for_restore == library.restore_id` | Rename to `previous/kento.previous.db` (the commit happened) |
| `previous/…pending.db` | otherwise | Delete (the commit didn't happen) |
| `previous/kento.previous.db` | `kept_for_restore != library.restore_id` | Delete (stale, or the undo committed) |

The live database itself needs no repair: SQLite rolls back an uncommitted transaction.

## Validation rules from the spec

| Rule | Requirement |
| --- | --- |
| Validate the whole archive into the staged copy before the live library is locked | FR-001 |
| One transaction for the replace; recovery table above for files | FR-002, FR-003, FR-017 |
| A protected file without a passphrase returns `PassphraseRequired` | FR-010 |
| Restore and undo leave sync tables empty and no session | FR-014 |
| Only one previous copy; a new commit replaces it | FR-016 |
| Remove deletes the previous copy; undo then returns `NothingToUndo` | FR-018 |
