# Contract: backup, restore, and undo in Settings

The user-facing contract for the Backup section of Settings, on iPhone and Mac. Copy is
indicative; final wording follows the brand's lowercase "kento" and stays plain. Every
control has a VoiceOver label and supports Dynamic Type; nothing relies on colour alone
(N-07).

## Backup section

| Control | Shown when | Action |
| --- | --- | --- |
| Back Up Library… | always | Sheet: optional passphrase (entered twice, with a show/hide toggle and the note "If you forget it, the backup can't be opened"). Then progress, then the system Save to Files dialog (`fileExporter`). File name `kento-backup-YYYY-MM-DD-HHMMSS.zip`. |
| Export Subscriptions (OPML) | always | Share sheet (`ShareLink`) with `kento-subscriptions.opml` |
| Export Library (JSON) | always | Share sheet with `kento-library.json` |
| Restore from Backup… | always | Restore flow below |
| Undo Last Restore… | a previous copy exists | Undo flow below |
| Previous library: *size*, Remove | a previous copy exists | Confirmation, then deletes the copy |

The footer says that a backup without a passphrase holds the whole library unencrypted.

## Restore flow

1. The system file picker (ZIP and kento backup types).
2. Progress: "Checking backup…" (cancellable).
3. If `PassphraseRequired`: a passphrase prompt. `WrongPassphraseOrDamaged` shows "That
   passphrase didn't open this backup, or the file is damaged" and asks again.
4. Preview: date made and counts (items, highlights, notes, feeds, review cards). Then:
   - "Restoring replaces your whole library. You can undo this once." with **Replace
     Library** (destructive) and **Cancel**; or, when there isn't room to keep the current
     library (R11), "There isn't enough space to keep your current library, so this restore
     can't be undone." with **Restore Without Undo** (destructive) and **Cancel**.
   - If sync is set up: "Sync will be turned off. Set it up again afterwards." (D2)
5. Commit: a full-screen progress view that can't be dismissed; other screens are blocked.
6. Done: a confirmation with the counts; every list reloads.

Refusals (FR-005), one plain sentence each, and the library is unchanged:

| Error | Message |
| --- | --- |
| `NotABackup` | "This file isn't a kento backup." |
| `Damaged` | "This backup is damaged and can't be restored." |
| `NewerVersion` | "This backup was made by a newer version of kento. Update kento to restore it." |
| `InsufficientSpace` | "There isn't enough free space to restore this backup." |
| `Io` | "kento couldn't read this file." |

## Undo flow

1. Confirmation: "Put back the library replaced on *date*? Changes made since then will be
   lost." with **Undo Restore** (destructive) and **Cancel**.
2. The same full-screen progress as commit.
3. Done: a confirmation; every list reloads; the Undo control disappears.

## Side effects

- While a backup is being written, Restore and Undo are disabled; while a restore is checked
  or committed, Back Up and the exports are disabled.

- While a restore is checked or committed, share captures wait in the staging folder; they
  are ingested after it finishes (FR-013).
- `kentoLibraryDidChange` and `kentoReviewStateChanged` are posted after commit and undo.
