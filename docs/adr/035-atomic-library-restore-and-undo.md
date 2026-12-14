# ADR-035: Atomic Library Restore and One-Step Undo

**Status**: Accepted
**Date**: 2026-12-14
**Deciders**: kafkade
**Amends**: ADR-020 (adds `previous/` and `restore-staging/` to the on-device layout, both
excluded from device backup)

> Accepted with the plan for [spec 001](../../specs/001-safe-restore-backup/spec.md)
> (R-12, #252). Detail is in that spec's
> [research](../../specs/001-safe-restore-backup/research.md) and
> [data model](../../specs/001-safe-restore-backup/data-model.md).

## Context

The app restores a backup by clearing the library, committing that, and only then reading the
archive (`crates/kento-uniffi/src/lib.rs:2017`). Any failure after the clear leaves an empty
library. The release contract requires a restore that validates first and leaves the original
intact on a corrupt, unsupported, or interrupted restore (R-12). The maintainer also chose to
keep the replaced library so one restore can be undone (spec decision D3), and that restores
leave sync unenrolled (D2).

The app holds one `Library` object, with one database connection, for its lifetime, and the
database runs in WAL mode.

## Decision

1. **Stage, then replace in one transaction.** A restore first writes the backup into a
   separate staged database (`restore-staging/`), so every check happens before the library
   is touched. Confirming copies the staged database into the live one inside a single SQLite
   transaction on the live connection (`ATTACH`, delete all library tables, `INSERT … SELECT`,
   foreign-key check, commit). SQLite's rollback makes the replace all-or-nothing, including
   on termination.
2. **Keep one previous copy for undo.** Before the replace, `VACUUM INTO` writes the live
   library to `previous/kento.previous.pending.db`, with its sync tables cleared. After the
   commit it is renamed to `previous/kento.previous.db`. Undo uses the same one-transaction
   replace from that copy, then deletes it. Only one copy is kept.
3. **A local marker decides recovery.** A new local-only table, `local_library_state`
   (migration V17), holds the `restore_id` that produced the library. A previous copy records
   the id it was kept for. On open, staged files are deleted, and a previous or pending copy
   is kept only if its id matches the live library's.
4. **Restore and undo clear sync enrollment.** Sync tables are replaced with empty ones and
   the in-memory session is dropped. The reader enrols again; sync treats the result as a new
   local library.
5. **Both new directories are excluded from device backup**, like `blobs/` (ADR-020 §4).

## Consequences

### Positive

- No restore or undo outcome leaves an empty or mixed library.
- Recovery needs no prompt: it is decided by files plus one database value.
- The restore table list is one list in `kento-storage`, with a test that fails when a new
  table is on no list.

### Negative

- Schema version 17: backups from this build are refused by older builds.
- A kept copy can double the library's storage until the next restore or until the reader
  removes it.
- Commit and undo hold the database lock for the copy and the replace; the app shows a
  blocking progress view meanwhile.

## Alternatives considered

- **Reset, then insert** (today): the cause of the data loss.
- **SQLite online backup API**: copies whole files, but all-or-nothing behaviour for a
  multi-step copy into a WAL database is harder to prove, and it needs a new `rusqlite`
  feature.
- **Swap database files and reopen**: needs every holder of the connection to release it,
  and the missing-file window needs its own recovery.
- **Keep the parsed backup in memory until confirmation**: simple, but holds a whole library
  in memory on iPhone.

## Related

- ADR-019 (FFI errors), ADR-020 (mobile storage), ADR-021 (share extension never opens the
  database), ADR-022 and ADR-024 (sync bookkeeping and keys; keys never in backups),
  ADR-034 (alpha scope).
