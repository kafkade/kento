# ADR-036: Adopt the Shared kafkade Vault Format

**Status**: Accepted
**Date**: 2026-12-26
**Deciders**: kafkade
**Amends**: ADR-034 (D-08 sync envelope, D-10 key custody and encryption at rest), ADR-024
(key custody, recovery, and encryption at rest for the Apple app), ADR-022 and ADR-030 (the
envelope the Apple app syncs), [spec 001](../../specs/001-safe-restore-backup/spec.md) D1
(backups unencrypted by default), and `docs/release-alpha.md` (J13, R-12, R-17, R-19, OD-2, and the
at-rest exclusion), and the developer CLI's backup

> Approved by the maintainer on 2026-12-26, closing
> [kafkade-core](https://github.com/kafkade/kafkade-core)'s Phase 0 for kento. The shared
> format lives there; this ADR links to it and doesn't copy it.

## Context

The kafkade apps are moving to one vault format, shared Rust crates, and shared Swift
modules, kept in [kafkade-core](https://github.com/kafkade/kafkade-core). Its
[design](https://github.com/kafkade/kafkade-core/blob/main/docs/design.md) and
[vault format](https://github.com/kafkade/kafkade-core/blob/main/docs/vault-format.md) were
approved on 2026-12-25. kento uses the
[Standard key policy](https://github.com/kafkade/kafkade-core/blob/main/docs/design.md#two-key-policies).

kafkade-core's Phase 0 ends when each app approves the accepted decisions the shared design
reopens. For kento these are
([roadmap](https://github.com/kafkade/kafkade-core/blob/main/docs/roadmap.md#accepted-decisions-this-reopens)):

- ADR-034 D-10: no encryption at rest in the alpha.
- Spec 001 D1: backups are unencrypted unless the reader chooses a passphrase.
- How a second device gets the sync key: ADR-034 D-10 keeps it in iCloud Keychain, backed up
  by kento's own recovery kit.

Nothing in kafkade-core is built yet except `kafkade-store`'s migration runner (v0.1.0). Since
2026-12-25 kento has paused building sync (#259); its two-device experiment (#258) goes on.

## Decision

| ID | Decision |
| --- | --- |
| D-01 | **Encryption at rest is always on.** The library is encrypted with a random database key that stays on the device ([Standard policy](https://github.com/kafkade/kafkade-core/blob/main/docs/vault-format.md#keys), [local library](https://github.com/kafkade/kafkade-core/blob/main/docs/vault-format.md#local-library)). There is no setting to turn it off and no fallback to an unencrypted library. A missing key or a failed check never creates, resets, or replaces a library. This arrives when kento adopts the shared store, in kafkade-core's [Phase 1](https://github.com/kafkade/kafkade-core/blob/main/docs/roadmap.md#phase-1-storage-and-keys), after the pilots. Until then, use only data you can afford to lose. Replaces the last sentence of ADR-034 D-10. It is requirement R-19 in `docs/release-alpha.md`. |
| D-02 | **A normal backup is always encrypted**: an [age file with a passphrase](https://github.com/kafkade/kafkade-core/blob/main/docs/vault-format.md#backup-file) (scrypt, 256 MiB) around a restricted tar archive (vault format D4, D6). It replaces kento's own backup archive and its optional passphrase container in the app. A restore goes into a new library beside the current one and starts with no link to sync, which spec 001 D2 and ADR-035 already require. Arrives in kafkade-core's [Phase 2](https://github.com/kafkade/kafkade-core/blob/main/docs/roadmap.md#phase-2-backups-and-deletion). Replaces spec 001 D1. |
| D-03 | **An unencrypted copy is a separate choice**, never automatic, scheduled, or the default, and never holding keys or codes. Each time, the app says plainly that anyone with the file can read it and asks to confirm ([encryption is always on](https://github.com/kafkade/kafkade-core/blob/main/docs/design.md#encryption-is-always-on)). kento's OPML and JSON exports follow the same rule, and the app warns separately when a copy includes anything that works like a password, such as a private feed address. |
| D-04 | **The sync key stays out of iCloud Keychain by default** (vault format D9). It is random, made when sync is turned on, and kept on this device. A second device scans or types the shared [30-character recovery code](https://github.com/kafkade/kafkade-core/blob/main/docs/vault-format.md#the-code) (D2), or scans a [device QR code](https://github.com/kafkade/kafkade-core/blob/main/docs/vault-format.md#device-qr-code) from a device already set up (D10). iCloud Keychain is a choice the reader can turn on, after the app explains what it means. The shared code replaces kento's own recovery kit. A missing key still means "waiting for the key", never "new library". Replaces the key storage and recovery kit in ADR-034 D-10. |
| D-05 | **What the app syncs is a shared [sealed record](https://github.com/kafkade/kafkade-core/blob/main/docs/vault-format.md#sealed-record)** (XChaCha20-Poly1305, HKDF-SHA256). It replaces kento's own envelope (ADR-022, ADR-024, ADR-030) for the Apple app. kento keeps its merge rules (ADR-023). Arrives in kafkade-core's [Phase 3](https://github.com/kafkade/kafkade-core/blob/main/docs/roadmap.md#phase-3-sync). Replaces the envelope reuse in ADR-034 D-08. |
| D-06 | **No signed device list on top of the shared format.** ADR-030's per-device Ed25519 signatures and roster go for the Apple app. The shared sealed record already ties each batch to the app, library, name, kind, key version and generation, and its old-key rules and key changes keep a removed device out. kafkade-core allows public keys only where a secret key can't do the job, and never elliptic curves alone ([quantum computers and AI](https://github.com/kafkade/kafkade-core/blob/main/docs/vault-format.md#rules)). Decided 2026-12-26, following the maintainer's rule for brega: keep such signatures only if absolutely needed. The two-device experiment (#258) still proves the CloudKit transport (ADR-034 D-09). |
| D-07 | **Order of adoption**: storage and keys in kafkade-core Phase 1, backups in Phase 2, sync in Phase 3. Until each lands, kento's current code for that part stays as it is, and work that would be replaced stays paused. Nothing in kento waits for kafkade-core's [Phase 4](https://github.com/kafkade/kafkade-core/blob/main/docs/roadmap.md#phase-4-fix-the-format-then-real-data), including the 14-day daily-use gate in `docs/release-alpha.md`. Until Phase 4 fixes the format, kafkade-core's rule applies: use only data you can afford to lose. |
| D-08 | **The developer CLI's backup follows the app.** `export backup` writes, and the CLI restores, the same shared backup file the app uses (D-02), so spec 001 FR-008 (one shared format) stays true. It moves together with the app, in kafkade-core's [Phase 2](https://github.com/kafkade/kafkade-core/blob/main/docs/roadmap.md#phase-2-backups-and-deletion). |

### Kept

- Sync is opt-in and uses the reader's CloudKit private database (ADR-034 D-08).
- Rust decides and Swift carries: Swift holds Keychain and CloudKit code (ADR-034 D-03).
- Keys never go into a backup (ADR-024). A restore, or an undo of one, leaves sync off (spec
  001 D2, ADR-035).
- Conflict policy by entity type (ADR-023).
- The dormant relay, its onboarding, and the developer CLI keep the design in ADR-022,
  ADR-024, and ADR-030. Those ADRs still describe that code; they aren't the plan for the
  Apple app's storage, backups, or keys.

## Consequences

### Positive

- kento gets encryption, backups, recovery, and the sync record once, from code shared and
  reviewed with the other kafkade apps, instead of keeping its own.
- A backup is a public format that `age` can open without kento.
- Taking over the reader's Apple account and Keychain isn't enough to read synced data by
  default.

### Negative

- kento's storage, backup, and sync milestones now wait on kafkade-core's phases.
- A second device needs the recovery code or a device already set up, unless the reader turns
  on iCloud Keychain.
- Every normal backup needs a passphrase. A forgotten passphrase loses that backup.
- kento's current backup files and sync design are replaced, not migrated. No real data
  exists, so nothing needs to move.

### Neutral

- Merge rules, screens, and wording stay kento's own decisions.

## Alternatives considered

- **Keep kento's own formats.** Rejected by the maintainer: each app would build and review
  the same pieces separately.
- **Keep the sync key in iCloud Keychain by default.** Rejected (vault format D9): anyone who
  takes over the Apple account and its Keychain could then read synced data.

## Related

- [kafkade-core vault format](https://github.com/kafkade/kafkade-core/blob/main/docs/vault-format.md),
  including [decisions](https://github.com/kafkade/kafkade-core/blob/main/docs/vault-format.md#decisions)
  and [what changes in each app](https://github.com/kafkade/kafkade-core/blob/main/docs/vault-format.md#what-changes-in-each-app)
- [kafkade-core roadmap](https://github.com/kafkade/kafkade-core/blob/main/docs/roadmap.md)
- [ADR-022](022-sync-protocol-and-envelope-model.md), [ADR-024](024-device-onboarding-and-key-lifecycle.md),
  [ADR-030](030-sync-trust-hardening.md), [ADR-034](034-iphone-mac-first-product-direction.md),
  [ADR-035](035-atomic-library-restore-and-undo.md)
- [Spec 001](../../specs/001-safe-restore-backup/spec.md) and
  [release-alpha.md](../release-alpha.md)
