# ADR-034: iPhone + Mac First Product Direction, and the Rename to kento

**Status**: Accepted (D-08 and D-10 amended 2026-12-26 by
[ADR-036](036-adopt-shared-kafkade-vault-format.md))
**Date**: 2026-12-06
**Deciders**: kafkade
**Amends**: ADR-007 (platform boundaries: who performs HTTP), ADR-009 (the CLI is no longer the
primary surface), ADR-020 (storage fallback), ADR-022 / ADR-024 / ADR-025 (sync transport,
enrollment, and scheduling for the Apple app), ADR-030 (which trust guarantees the CloudKit
transport must keep)
**Dormant for the alpha (not superseded)**: ADR-016, ADR-017, ADR-018, ADR-026, ADR-027,
ADR-028, ADR-029, ADR-031

> Product-level decision record for the alpha re-baseline. Scope details, requirement IDs, and
> acceptance criteria live in [release-alpha.md](../release-alpha.md). Modelled on the sibling
> project's re-baseline (kafkade/toku ADR-017).

## Context

The project shipped CLI/TUI-first (ADR-009), then added a web server (ADR-016), a self-hosted
end-to-end-encrypted relay (ADR-022–026, ADR-029–031), and an iOS app over UniFFI (ADR-019–021).
Every surface moved forward at once, and none is yet something the owner uses daily on the
devices where reading actually happens. The owner wants an alpha on **iPhone and Mac** first,
with everything else paused until those two surfaces are in use.

An assessment of `apps/ios` and `crates/pergamon-uniffi` (2026-12-06) found:

- The iOS app opens a real on-device SQLite library through `Library.open(path:)`
  (`apps/ios/Pergamon/App/AppEnvironment.swift`), and wires the offline reader, inbox triage,
  highlights and notes, the FSRS review queue, faceted search, tags and collections, and backup
  export/restore. The share extension stages captures for the app to finalize (ADR-021).
- Restore is not yet safe: `Library::restore_backup` resets the database before it reads the
  archive (`crates/pergamon-uniffi/src/lib.rs`), so an invalid or interrupted restore can leave
  an empty library. The backup ZIP holds table snapshots, not raw HTML blobs.
- If the persistent open fails, the app falls back to an in-memory seeded library, and
  `StagingFinalizer` still drains and deletes share captures into it, so captures can be lost.
  The demo corpus is also seeded into the real library on first launch.
- The UniFFI surface has **no feed subscribe or refresh**, **no importers**, and share ingest
  creates a bookmark without fetching or extracting the page.
- There is **no macOS target**, no signing team, no iCloud entitlement, no app icon, and no
  Swift UI tests. The deployment target is iOS 17. The `ios.yml` *Build & test* job is not a
  required check.
- Sync in the facade is hard-wired to the relay: `Library` holds a concrete
  `SyncEngine<HttpTransport>`, and the `Transport` trait (`crates/pergamon-sync/src/transport.rs`)
  is synchronous and assumes a relay-assigned monotonic sequence. It is not a UniFFI callback
  interface. `configure_sync` / `background_refresh` drive relay sync, not feed refresh.
- ADR-007 says only `pergamon-cli` performs HTTP. The server crates and the UniFFI facade
  (through `pergamon-sync`'s `http` feature) already do too.

Separately, the name *pergamon* cannot ship: a reading app named **Pergamon** is live on the App
Store for iPhone, iPad, and Mac; a 2026 USPTO filing for PERGAMON covers software; and Pergamon
Press is an Elsevier imprint. The roadmap's naming rationale (§17) was also wrong about the
word's meaning and length.

## Decision

| ID | Decision |
| --- | --- |
| D-01 | **Primary platforms are iPhone and Mac.** The CLI/TUI is kept as an unreleased **developer tool** (D-11). The web UI (`pergamon-server`), the self-hosted relay and managed hosting (`pergamon-sync-server`, milestones v1.2–v2.0), the Obsidian plugin, and the Phase 8 moonshots (browser extension, AI, email digest) become **dormant**. |
| D-02 | **The product is renamed kento** (lowercase everywhere). *Kentō* (見当) are the woodblock printer's registration marks that make every pass line up; the word also means one's bearings. Chosen through a three-model naming round (GPT, Gemini, Grok) with App Store, crates.io, and trademark screening; no reading, notes, or RSS app uses the name. **Pass 1** renames the brand and the documentation. The app's display name and identifiers change with the multiplatform target and signing work (D-04, release-alpha R-14). The repository, crates (`pergamon-*`), CLI binary, Swift package (`PergamonKit`), database filename, and keyring service are renamed later, each in its own tracked issue, and never as a side effect of other work. |
| D-03 | **Rust stays the core; Swift is UI and platform glue.** The app keeps UniFFI and `PergamonKit` (ADR-019). Domain rules, feed parsing, extraction, import, export, crypto, and sync reconciliation stay in Rust. Swift owns Keychain, CloudKit, file pickers, the share sheet, and background-task scheduling. |
| D-04 | **One multiplatform SwiftUI app target** for iPhone and Mac with one bundle ID, **`com.kafkade.kento`**, App Group `group.com.kafkade.kento`, and iCloud container `iCloud.com.kafkade.kento`. The share extension keeps its own ID under the app's. The Xcode project stays generated from `apps/ios/project.yml`. If one target fails distribution validation, that is escalated to the owner as a new decision rather than silently splitting the target. Moving off `dev.pergamon.*` happens once, together with signing, in the target issue. |
| D-05 | **Network ownership (amends ADR-007 for the active app).** HTTP happens only at the edges: the CLI, and the Apple facade `pergamon-uniffi` on the app's behalf, for feed fetching (conditional GET), page fetching on save, and sync transport adapters. `pergamon-core` stays zero-I/O, and `pergamon-feed` / `pergamon-extract` keep parsing bytes without doing network access. The share extension stays staging-only (ADR-021). The dormant server crates keep the network behaviour they already have. |
| D-06 | **Alpha scope is the connected reading loop**: subscribe to feeds and refresh on device; save a URL from the share sheet and extract it; read offline; triage; highlight and note; review with FSRS; search; tags and collections; import OPML, Readwise, Kindle, Raindrop, and Pocket; back up, export, and restore. Details and acceptance criteria are in release-alpha.md. |
| D-07 | **Feed refresh is foreground-first.** Refresh runs on launch, on foreground, and on pull-to-refresh, honouring conditional GET and per-feed backoff. iOS background refresh (`BGAppRefreshTask`) is best-effort and never required for correctness. Failures keep the last good items and surface per-feed health. |
| D-08 | **Sync is opt-in and uses the user's CloudKit private database** to carry client-encrypted operations. The relay, its HTTP client, and its accounts are not used by the apps. The existing envelope and conflict model (ADR-022, ADR-023) are reused where they fit; a new transport adapter is needed because CloudKit has no relay-assigned sequence. The CloudKit transport lives in Swift behind a Rust-defined interface (outbox and inbox of opaque records, with durable checkpoints). Sync runs on launch, on foreground, and on demand only; background or silent-push sync is out of the alpha (unlike feed refresh, D-07, which may also run as best-effort background work). |
| D-09 | **A two-device CloudKit spike gates the sync stage (M2).** Before sync work starts, a spike must show: a durable outbox/inbox with checkpointing; retry and dedupe of records; first-device bootstrap and a fresh second device; resumable interrupted pulls; reinstall and recovery not creating a second library; and how the signer/roster guarantees of ADR-030 are kept or explicitly replaced. The spike also decides whether article bodies and blobs sync or are refetched per device. |
| D-10 | **Key custody (amends ADR-024 for the Apple app).** The sync key is random, generated on opt-in, stored in iCloud Keychain (synchronizable), and backed up by a recovery kit shown once and verified before adoption. Enrollment is an explicit state machine: a missing Keychain item never means "new library". Local at-rest encryption is **not** part of the alpha (ADR-024 excludes it); the local library relies on OS data protection. |
| D-11 | **Out-of-scope code stays dormant in the repository**: out of the alpha, out of release artifacts, and out of gating CI where practical; labelled; revived or removed later by ADR. `release.yml` and `docker.yml` move to `.github/dormant-workflows/`. The CLI keeps building as a developer tool, is never pointed at the app's live library, and is not released. |
| D-12 | **Storage fallback and restore safety (amends ADR-020).** The app never drains or acknowledges share captures without a durable library, surfaces a failed open to the user, and never seeds demo content into a real library. Restore validates the archive before replacing the library, and a failed or interrupted restore leaves the original intact. |
| D-13 | **The alpha ships in two measurable stages**: **M1 local dogfood** (one device at a time, offline, everything except sync, including backup and restore) and **M2 sync** (after the D-09 spike: seed, then bidirectional encrypted sync between the owner's iPhone and Mac), followed by a 14-day daily-use gate on the TestFlight build. Personal distribution only (development and TestFlight internal builds). |
| D-14 | **Platform floor is iOS 26 / macOS 26**, matching the sibling apps and the owner's devices (confirmed 2026-12-06, release-alpha OD-1). Applied consistently to XcodeGen, SwiftPM, `scripts/build-ios.sh`, and CI (#246). |

> **Amended by [ADR-036](036-adopt-shared-kafkade-vault-format.md) (2026-12-26).** kento adopts
> the shared [kafkade vault format](https://github.com/kafkade/kafkade-core/blob/main/docs/vault-format.md).
> **D-10:** encryption at rest is always on, with no off switch and no unencrypted fallback,
> once kento adopts the shared store; until then, use only data you can afford to lose. The sync key stays out of
> iCloud Keychain by default: a second device uses the shared recovery code or a QR code from a
> device already set up, and iCloud Keychain is the reader's choice. The shared code replaces
> the recovery kit. "A missing Keychain item never means new library" is kept. **D-08:** what
> the app syncs is the shared sealed record, not kento's envelope; the conflict model (ADR-023)
> and CloudKit as the transport are kept. ADR-030's signed device list goes for the app
> (ADR-036 D-06).

## Consequences

### Positive

- One place to judge progress: the alpha requirements, on the two devices that matter.
- The existing Rust core, importers, extraction, FSRS engine, and most of the app's screens are
  reused; the work is mostly wiring, a Mac target, and a new sync transport.
- No server to run for sync; the user's own iCloud carries only ciphertext.
- The name can be reserved and shipped without a known same-category conflict.

### Negative

- The self-hosted relay, web UI, and managed-hosting plans stop moving. Work in v1.2–v2.0 is
  parked, and the relay-specific sync code is unused by the apps for now.
- CloudKit ties alpha sync to Apple IDs and iCloud availability, and needs a new transport
  adapter with its own correctness proof (D-09).
- Two names coexist (`kento` product, `pergamon-*` code) until rename pass 2 lands.

### Neutral

- ADRs for dormant areas stay valid descriptions of that code; they are not superseded.
- The CLI remains the fastest way to exercise the core in development.

## Alternatives considered

- **Keep all surfaces moving.** Rejected: nothing reaches daily use on the owner's devices.
- **Use the existing relay for alpha sync.** Rejected by the owner: it requires running a
  server; CloudKit needs none.
- **Mac Catalyst instead of a native multiplatform target.** Rejected by the owner, matching
  toku.
- **Keep the name pergamon.** Rejected: a same-category App Store conflict and a 2026 software
  trademark filing.

## Related

- [release-alpha.md](../release-alpha.md) — scope, requirements, stages, release gate
- [ADR-007](007-platform-boundaries.md), [ADR-009](009-clitui-design-and-command-structure.md),
  [ADR-019](019-uniffi-boundary-and-error-mapping.md),
  [ADR-020](020-mobile-storage-ownership-and-cache-policy.md),
  [ADR-021](021-share-extension-ingestion-contract.md),
  [ADR-022](022-sync-protocol-and-envelope-model.md),
  [ADR-024](024-device-onboarding-and-key-lifecycle.md),
  [ADR-025](025-background-sync-scheduling-and-offline-policy.md),
  [ADR-030](030-sync-trust-hardening.md)
