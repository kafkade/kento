# Alpha release scope — source of truth

**Status:** Approved 2026-12-06 (owner), with open decisions listed at the end.
Product direction: [ADR-034](adr/034-iphone-mac-first-product-direction.md).
GitHub milestone: *Alpha — kento iPhone + Mac (personal)*; order of work: roadmap issue #263.

## Which document governs

| Question | Governing document |
| --- | --- |
| What is in or out of the alpha, and how readiness is judged | **This file** |
| Why consequential decisions were made | [ADRs](adr/README.md); the alpha direction is [ADR-034](adr/034-iphone-mac-first-product-direction.md) |
| Long-term product vision and history | [roadmap.md](roadmap.md) — where it disagrees with this file on scope or platform priority, **this file wins** |

Requirement IDs below are stable; issues, PRs, and tests reference them.

## Target user and problem

- **User:** the owner first — a reader with an iPhone and a Mac, years of feeds in Inoreader,
  saves in Pocket and Raindrop, and highlights in Readwise and Kindle, who wants all of it in
  one private place.
- **Problem:** reading happens on the phone and the laptop, not in a terminal. Subscribing to
  a feed, saving a page from Safari, highlighting on the couch, and reviewing on the Mac need to
  be native, quick, and offline-capable, without running a server.
- **Core value:** one private, local-first app on both devices where feeds and saved pages
  arrive, get triaged, get read, and leave behind highlights that come back for review.

## Essential journeys

| ID | Journey | Boundary |
| --- | --- | --- |
| J1 | A fresh install, and every relaunch, opens a local library with no prompts. | No account, Apple ID, server, or network required. |
| J2 | Subscribe to a feed by URL or site address, and see new items after refresh. | RSS, Atom, JSON Feed; feed discovery from a site URL. |
| J3 | Save a page from the share sheet (URL, optionally selected text); it appears in the inbox with its extracted article. | Extension stages only; the app fetches and extracts. |
| J4 | Triage the inbox: later, reference, reading, archive, discard; mark read or unread. | Core state machine. |
| J5 | Read an item offline in a clean reader view. | Extracted text stored locally. |
| J6 | Highlight a passage, add a note, and turn it into a review card. | Text highlights in the reader. |
| J7 | Review due cards with FSRS and see what is due next. | Existing FSRS-5 engine. |
| J8 | Search everything, with filters for type, status, tag, source, and date. | FTS5. |
| J9 | Organize with tags and nested collections. | Existing model. |
| J10 | Import from OPML, Readwise CSV, Kindle *My Clippings.txt*, Raindrop CSV, and Pocket HTML, with a preview before committing. | Idempotent re-import. |
| J11 | Back up to Files, export open formats, and restore from a backup. | Offline; no Apple ID needed. |
| J12 | Opt in to sync: changes on the iPhone appear on the Mac and back, including offline edits on both. | Same Apple ID, CloudKit private database, ciphertext only. |
| J13 | Recover sync on a fresh device with the recovery code or a QR code from a device already set up, or from iCloud Keychain if the reader turned it on (ADR-036). | No server-side recovery. |

## Stages

| Stage | Exit criteria |
| --- | --- |
| **M1 — local dogfood** | Signed builds on iPhone and Mac (R-14) and the native Mac app (R-13); durable library and capture safety (R-01, R-02); feeds (R-03, R-04); save and extract (R-05); triage, reader, highlights, review, search, organize (R-06…R-10); importers (R-11); backup and restore (R-12); encryption at rest (R-19); relaunch offline. |
| **M2 — sync** | The CloudKit spike passes (R-15); bidirectional encrypted foreground sync on fixtures and on the owner's devices (R-16, N-01); recovery on a fresh device (R-17); version safety (R-18). |
| **Gate** | The 14-day daily-use run on the TestFlight distribution candidate (see "Release is ready when"). |

## Requirements

### Functional

| ID | Requirement | Acceptance criteria |
| --- | --- | --- |
| R-01 | Local library (J1) | A fresh install opens a working, empty local library without iCloud, Keychain, or network; relaunch opens it without prompts; no demo content is ever seeded into a real library. |
| R-02 | Durable storage and capture safety (J1, J3) | If the library cannot be opened, the app says so and offers recovery steps instead of silently opening an in-memory library; share captures are never drained or deleted without a durable library; a test covers open failure → relaunch → each capture ingested exactly once. |
| R-03 | Subscribe to feeds (J2) | Add by feed URL or site URL (discovery); duplicate subscriptions are refused; OPML folders are kept; unsubscribe removes the subscription and keeps saved items. |
| R-04 | Refresh feeds (J2) | Refresh on launch, on foreground, and on pull-to-refresh, with conditional GET (ETag / Last-Modified) and per-feed backoff; no network means no error dialogs; per-feed health is visible; iOS background refresh is best-effort only. Fetching happens in `kento-uniffi` (ADR-034 D-05). |
| R-05 | Save and extract (J3) | A URL shared from Safari or another app appears in the inbox within five seconds of the app being opened; the app fetches the page, stores the raw HTML and the extracted article, and keeps the selected text as a highlight when present; a page that cannot be fetched stays saved as a bookmark and can be retried; duplicates by canonical URL open the existing item. |
| R-06 | Triage (J4) | Status transitions follow the core state machine from the inbox, the reader, and swipe actions; read state is separate from status. |
| R-07 | Reader (J5) | Extracted text renders readably offline with Dynamic Type; open original in the browser; the reader keeps the reading position. |
| R-08 | Highlights and notes (J6) | Select text to highlight, add or edit a note, delete; highlights survive relaunch and re-extraction; a highlight can be enabled for review. |
| R-09 | Review (J7) | Due cards are shown with the source passage; grading follows FSRS-5 in `kento-core`; the due count matches the core for the same database. |
| R-10 | Search and organize (J8, J9) | Faceted search through a paged query; tags and nested collections can be created, assigned, renamed, and removed from both devices. |
| R-11 | Import (J10) | Pick a file in the system file picker on iPhone and Mac; preview counts and warnings; commit in one transaction; re-importing the same file creates no duplicates and never overwrites user edits. Sources: OPML, Readwise CSV, Kindle *My Clippings.txt*, Raindrop CSV, Pocket HTML. |
| R-12 | Backup, export, restore (J11) | Backup to Files, always encrypted with a passphrase, with an unencrypted copy only as a separate choice after a warning (OD-2, ADR-036); restore validates the archive before touching the library, and tests show a corrupt, unsupported, or interrupted restore leaves the original library intact; a clean-device restore recovers items, extracted text, highlights, notes, tags, collections, subscriptions, and review state (raw HTML snapshots are refetched, as the backup holds table snapshots only); OPML and JSON export through the share sheet; a restore, or an undo of one, turns sync off, and the reader sets it up again (spec 001 D2). |
| R-13 | Native Mac app | The same target runs as a native Mac app with a sidebar layout, keyboard shortcuts for triage and reading, and the share extension; no UIKit-only APIs in shared code. |
| R-14 | Signing and identity | Bundle ID `com.kafkade.kento`, App Group `group.com.kafkade.kento`, iCloud container `iCloud.com.kafkade.kento`; App Store Connect record named "kento" with iOS and macOS platforms; the app's display name is "kento"; share → relaunch verified on a **signed** iPhone and a **signed** Mac, not only the Simulator. If one multiplatform target fails distribution validation, the owner decides how to proceed. |
| R-15 | CloudKit transport spike (gates M2) | Two devices: durable outbox/inbox with checkpoints; retry and dedupe; first-device bootstrap and a fresh second device; resumable interrupted pulls; reinstall does not create a second library; the ADR-030 signer/roster guarantees are kept or their replacement is written down; decides whether article bodies and blobs sync or are refetched. Findings recorded in an ADR before R-16 starts. |
| R-16 | CloudKit sync (J12) | Opt-in; changes appear on the other device during foreground sync once both are online; offline edits on both converge regardless of delivery order, duplication, or retry; every relationship the alpha writes (items, status, read state, highlights, notes, review cards and logs, tags, collections and memberships, subscriptions) syncs incrementally; joining a second populated library is refused without data loss. |
| R-17 | Sync recovery (J13) | Enrollment distinguishes new remote library, existing remote with a verified key, existing remote awaiting the key, and an unavailable or changed iCloud account; a fresh device recovers with the recovery code or a device QR code, or from iCloud Keychain if the reader turned it on (ADR-036); a wrong code is rejected; signing out of iCloud pauses sync without deleting local data. |
| R-18 | Version safety | Records carry a schema/envelope version; a device that receives records it cannot apply pauses sync, keeps them pending, keeps local data intact, and tells the user to update. |
| R-19 | Encryption at rest, always on (J1) | Added 2026-12-26 by [ADR-036](adr/036-adopt-shared-kafkade-vault-format.md). The library is always encrypted through kafkade-core's shared store, with a random key kept on this device only; there is no setting to turn it off and no fallback to an unencrypted library; a missing key or a failed key check never creates, resets or replaces a library; nothing readable is left in the library's files, journals or temporary files. Depends on kafkade-core's [Phase 1](https://github.com/kafkade/kafkade-core/blob/main/docs/roadmap.md#phase-1-storage-and-keys). |

### Non-functional

| ID | Constraint | Acceptance criteria |
| --- | --- | --- |
| N-01 | Zero-knowledge transport | CloudKit records carry only versioned, authenticated envelopes plus opaque routing identifiers; tests assert tampered metadata is rejected and no plaintext fields are present, including for deletes. |
| N-02 | Local-first | Every journey except fetching feeds and pages, and sync, works in airplane mode and without an Apple ID. |
| N-03 | Shared core | Domain logic, feed parsing, extraction, import, export, crypto, and sync reconciliation in Rust; Swift holds UI and platform glue. |
| N-04 | One app codebase | One multiplatform SwiftUI target for iPhone and Mac; Xcode project generated from committed XcodeGen config. |
| N-05 | CI | Rust tests for the active crates; app builds for iOS Simulator and macOS; Swift package and app tests on every PR that touches the app, its crates, or their dependencies. |
| N-06 | Responsiveness | Inbox and search render and actions complete in under 100 ms with 20,000 items, 500 feeds, and 5,000 highlights on the owner's devices. |
| N-07 | Accessibility baseline | VoiceOver labels on all controls, Dynamic Type, no meaning by colour alone. |
| N-08 | FFI safety | No panics escape the FFI; one owner opens, uses, and closes the database handle; network work never holds the database handle; cancellation on backgrounding is defined and tested. |
| N-09 | Distribution readiness | Privacy manifest and required-reason API declarations, export-compliance answers, app icon from the kento brand (the redrawn mark, [#300](https://github.com/kafkade/kento/issues/300)), and the CloudKit production schema are in place before the distribution candidate. |
| N-10 | Data ownership promise | Settings shows that the library stays on the user's devices with no kento account or servers, that data is never sold or shared, and exactly what network traffic happens: fetching the feeds the user subscribed to, discovering a feed from a site address the user typed, fetching pages the user saved (following redirects within a bounded limit), and, only if the user opts in, end-to-end-encrypted sync through their own iCloud. There are no analytics, telemetry, or third-party services. Every statement stays true of the shipped build. |

## Explicitly not in the alpha

- CLI/TUI as a product, the web UI, the self-hosted relay, server accounts, managed hosting.
- Obsidian plugin, browser extension, newsletters by email, AI features, smart collections,
  content rules, analytics.
- PDF reading and PDF highlights (PDF text extraction stays in the core).
- iPad-specific layouts, widgets, Siri and App Intents, watchOS.
- Silent-push or guaranteed background sync (foreground and launch sync only), merging two
  populated libraries.
- Languages other than English.
- Public App Store release and an external security review (both required before a public
  release, not for this personal alpha).

## Release is ready when

1. R-01…R-19 and N-01…N-10 pass their acceptance criteria.
2. The owner has used the TestFlight distribution candidate daily on both devices for 14
   consecutive days with no data loss; a data-integrity fix restarts the clock.
3. A clean-device recovery (J13) and an offline backup restore (J11) have each succeeded at
   least once.
4. No open `security` issue and no open bug that loses data in the milestone.

## Existing out-of-scope code (containment)

Out-of-scope code stays in the repository **dormant**: out of the alpha, out of release
artifacts, and out of gating CI where practical; labelled; revived or removed later by ADR.
Each row says whether it has **landed** or is **planned** (tracked in the alpha milestone).

| Area | Containment |
| --- | --- |
| `kento-cli` (incl. TUI) | **Landed (policy):** developer tool: not a `default-member` and not built in CI; build and test it locally with `-p kento-cli`; not released; used only on scratch libraries or restored app backups, never on the app's live library. |
| `kento-server`, `kento-sync-server`, Docker files | **Landed (policy):** dormant: no new features; images not published. **Landed:** outside the workspace's `default-members`; not built or tested in CI. |
| `apps/obsidian-plugin` | **Landed (policy):** dormant: no new features; dependency updates only if they are security fixes. |
| `release.yml`, `docker.yml` | **Landed:** moved to `.github/dormant-workflows/`, where GitHub cannot run them. |
| `ci.yml` | **Landed:** gating check, test, clippy, and MSRV jobs cover the active crates (the workspace's `default-members`); `fmt --all` and the lockfile audit stay workspace-wide; the CLI and dormant server crates are not built in CI, and changes confined to them skip the Rust jobs. `apps/obsidian-plugin` has no CI. The aggregate `CI` job stays the only required check, so `kafkade/github-infra` (`repos/kento/main.tf`) needs no change. Renaming `CI` or requiring another check needs a matching IaC change. |
| Relay-only sync code (`HttpRelay`, server auth, onboarding over the relay) | Stays compiled and tested in the core crates. Removing it from the app's FFI surface (`configure_sync` and `background_refresh` drive the relay today) is **planned** with the CloudKit work (#259). |
| Milestones v1.2, v1.3, v2.0, and Phase 8 issues | **Landed** (#261): open issues labelled `dormant` (label defined in `kafkade/github-infra` `repos/kento/main.tf`); kept open; each milestone description notes it is paused by ADR-034; not worked on during the alpha. |

## Dependencies, assumptions, risks

- **Dependencies:** Apple Developer Program membership (CloudKit, iCloud Keychain, signing); the
  bundle ID, App Group, and iCloud container registered; the App Store Connect record "kento".
- **Assumptions:** one user, one Apple ID, two devices; up to 500 feeds and 20,000 items.
- **Risks:**
  - The App Store name "kento" is not reserved until the App Store Connect record exists;
    several unrelated apps use "Kento" in their names.
  - CloudKit is eventually consistent with quotas, and has no server sequence (R-15).
  - Fetching feeds and pages from the app makes the app a network client of arbitrary sites:
    timeouts, size limits, and redirect handling must be bounded.
  - Required status checks live in `kafkade/github-infra`; keep them equal to the `CI`
    aggregate.

## Resolved decisions

- **OD-1 (2026-12-06): platform floor is iOS 26 / macOS 26**, matching toku and the owner's
  devices. Applied to XcodeGen, SwiftPM, `scripts/build-ios.sh`, and CI in #246.
- **OD-2 (2026-12-14): backups can be passphrase-protected**, using the existing encrypted
  backup format as an option; plaintext stays the default (spec 001 D1). Shipped in #275.
  Amended 2026-12-26 by [ADR-036](adr/036-adopt-shared-kafkade-vault-format.md): a normal
  backup is always encrypted, in the shared format, and an unencrypted copy is a separate
  choice with a warning.

## Open decisions

| ID | Question | Proposal |
| --- | --- | --- |
| OD-3 | Do article bodies and blobs sync? | Decided by the R-15 spike: sync extracted text and highlights; refetch raw HTML per device unless the spike shows it is cheap. |
