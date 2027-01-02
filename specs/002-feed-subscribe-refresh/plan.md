# Implementation Plan: Subscribe to feeds and refresh them on iPhone and Mac

**Branch**: `002-feed-subscribe-refresh` | **Date**: 2027-01-01 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/002-feed-subscribe-refresh/spec.md` (Accepted
2027-01-01; D1: newest 20, D2: keep what the reader acted on, D3: 15-minute automatic rule and
backoff, D4: best-effort iPhone background refresh)

## Summary

This plan lets the reader subscribe to feeds by feed or site address, refresh them, see each
feed's health, and unsubscribe, on iPhone and Mac (R-03, R-04, #250).

- **HTTP:** the Rust facade (`kento-uniffi`) does the fetching under a bounded policy: time,
  size, and redirect limits, 6 requests at once, and 2 per host.
- **Rules and storage:** the pure rules (when a feed is due, backoff, the newest-20 selection)
  go in `kento-core`; discovery from HTML goes in `kento-feed`; and one transaction per feed,
  plus a soft unsubscribe, go in `kento-storage` (migration V18).
- **Refresh steps:** a refresh runs plan → fetch → apply, so the network never holds the
  database. A generation counter keeps a restore from mixing in stale results, and a cancel
  flag stops it cleanly.
- **Swift:** the app adds a feed list with health, a subscribe flow with discovery, refresh on
  launch, foreground, pull, and ⌘R, and iPhone background refresh. None of them shows an error
  dialog.

Design detail: [research.md](research.md), [data-model.md](data-model.md),
[contracts/](contracts/), and the draft
[ADR-037](../../docs/adr/037-feed-fetching-in-the-app.md).

## Technical Context

**Language/Version**: Rust 2024 edition, MSRV 1.95 (`Cargo.toml`); Swift with
`SWIFT_VERSION` 5.0 language mode (`apps/ios/project.yml`), Xcode 27, iOS 26 and macOS 26
(ADR-034 D-14)

**Primary Dependencies**:

- `feed-rs` 3 (parsing, unchanged).
- `reqwest` 0.12 blocking with `rustls-tls`. It's already in the app through `kento-sync`'s
  `http` feature; `kento-uniffi` now uses it directly, with no new features.
- `scraper` 0.29, already in the app through `kento-extract`; `kento-feed` now uses it.
- `url` 2, already in the workspace; `kento-uniffi` now uses it directly.
- UniFFI 0.33.
- SwiftUI, Network (`NWPathMonitor`), and BackgroundTasks (iOS only, through SwiftUI's
  `.backgroundTask`).

There are no new crates in `Cargo.lock`. `cargo deny` checks the new dependency edges
unchanged.

**Storage**: On-device SQLite (WAL) through `kento-storage`; migration
`V18__feed_subscriptions.sql` ([data model](data-model.md)).

**Testing**:

- `cargo test`: unit tests in `kento-core`, `kento-feed`, and `kento-storage`, and an
  integration test, `crates/kento-uniffi/tests/feeds.rs`, against an in-process fixture HTTP
  server built on `std::net` (research R13).
- `swift test` for KentoKit.
- `KentoUITests` on iPhone and Mac, run locally with `./scripts/ui-checks.sh`, not in CI.

**Target Platform**: iPhone (iOS 26) and Mac (macOS 26, native, Apple silicon)

**Project Type**: Mobile and desktop app over a Rust core (monorepo)

**Performance Goals**:

- A first subscription shows items within 10 s (SC-001).
- Pull to refresh with 50 feeds adds new entries within 10 s (SC-002).
- The inbox and search stay under 100 ms while 500 feeds refresh (SC-003, N-06).

**Constraints**:

- Network work never holds the database handle (N-08).
- No error dialogs for refresh.
- Everything but fetching works offline (N-02).
- Only the traffic listed in N-10.
- `Kento/Shared` has no UIKit-only or AppKit-only APIs (R-13).

**Scale/Scope**: One reader; up to 500 subscriptions and 20,000 items. Two PRs, following the
roadmap split of #250:

- **#250a, facade:** Rust, migration, FFI, and tests.
- **#250b, UI:** Swift, XcodeGen, and UI checks.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Check | Result |
| --- | --- | --- |
| I. AGENTS.md governs | `kento-core` stays zero-I/O (it gets only pure rules); HTTP only in `kento-uniffi` (D-05); Swift calls the core only through KentoKit; the project stays generated from `project.yml`; `thiserror` in libraries; no panics across the FFI. | Pass |
| II. Product truth and scope | Serves R-03 and R-04, and touches N-06, N-07, N-08, N-10, and R-13. It excludes article extraction (R-05), OPML import (R-11), and folder editing. Nothing here is under "Explicitly not in the alpha". | Pass |
| III. Approval gates | The spec was accepted 2027-01-01, and the plan and ADR-037 on 2027-01-01. Implementation needs its own authorization. PD-1 is decided from mockups before tasks (the maintainer's standing preference for visual choices). | Pass |
| IV. Evidence over claims | Every FR and SC has a named check below. Real-device steps are marked blocked (deferred until enrollment, #263). | Pass |
| V. Git and tracker boundaries | Work stays on `002-feed-subscribe-refresh`; agents stage and propose commits only. | Pass |
| VI. Specs are not releases | CHANGELOG `Unreleased` entries with each PR; the release notes must mention schema 18. | Pass |

*Post-design re-check (after Phase 1):* still passes.

- The persisted-format change (V18 and a new backup entry) follows the existing
  schema-version rule and is recorded in ADR-037.
- The FFI additions don't change any existing signature.

## Project Structure

### Documentation (this feature)

```text
specs/002-feed-subscribe-refresh/
├── plan.md              # This file
├── research.md          # Phase 0
├── data-model.md        # Phase 1
├── quickstart.md        # Phase 1
├── contracts/
│   ├── ffi-feeds.md     # Library feed calls and records
│   └── feeds-ui.md      # Screens, triggers, feedback, UI checks
├── checklists/
│   └── requirements.md  # Spec quality checklist
└── tasks.md             # Phase 2 (/speckit-tasks; not created here)
```

### Source Code (repository root)

```text
crates/
├── kento-core/src/
│   └── feed_schedule.rs          # NEW: is_due, backoff_after, select_first_fetch (pure)
├── kento-feed/
│   ├── Cargo.toml                # + scraper
│   └── src/discover.rs           # NEW: discover(html, base_url) -> Vec<FeedCandidate>
├── kento-storage/
│   ├── migrations/V18__feed_subscriptions.sql   # NEW
│   ├── src/
│   │   ├── db.rs                 # apply_feed_fetch, unsubscribe_feed, resubscribe, active-feed queries
│   │   ├── backup.rs             # + feed_skipped_entries.json (optional on read)
│   │   └── restore.rs            # + feed_skipped_entries in REPLACED_TABLES
│   └── tests/feed_apply_faults.rs               # NEW: atomic apply (fault injection)
└── kento-uniffi/
    ├── Cargo.toml                # + reqwest, url (workspace)
    ├── src/
    │   ├── lib.rs                # Library: generation counter, refresh state; new exports
    │   ├── restore.rs            # bump generation and cancel refresh on commit/undo
    │   └── feeds/
    │       ├── mod.rs            # FFI records, Library methods (contracts/ffi-feeds.md)
    │       ├── fetch.rs          # FetchPolicy, client, bounded body, redirect policy, error kinds
    │       └── refresh.rs        # plan → fetch → apply, worker pool, cancel, offline rule
    └── tests/
        ├── feeds.rs              # NEW: contract tests
        └── support/fixture_server.rs  # NEW: scripted HTTP server on std::net

apps/ios/
├── project.yml                   # iOS-only partial Info.plist (BGTask id, fetch mode); UI test files
├── KentoKit/Sources/KentoKit/Conveniences.swift  # Date helpers for feed records
├── Kento/Shared/
│   ├── App/AppEnvironment.swift  # owns the FeedRefresher; cancel on restore
│   ├── App/KentoApp.swift        # launch/foreground triggers; .kentoFeedBackgroundTasks()
│   ├── App/FeedRefresher.swift   # NEW: one refresh in flight, NWPathMonitor, status line
│   └── Features/Feeds/           # NEW: FeedListView, FeedRow, SubscribeForm, CandidatePicker, FeedItemsView
├── Kento/iOS/
│   ├── Info-iOS.plist            # NEW: BGTaskSchedulerPermittedIdentifiers, UIBackgroundModes=fetch
│   ├── App/BackgroundRefresh.swift  # NEW: .backgroundTask(.appRefresh) + scheduling
│   ├── Features/Inbox/InboxView.swift  # Feeds button, failing-feeds line, .refreshable → AllFeeds
│   └── Root/RootView.swift       # unchanged (PD-1: B keeps four tabs)
├── Kento/macOS/
│   ├── App/BackgroundRefresh.swift  # NEW: no-op scene modifier
│   ├── RootView.swift            # Feeds in the sidebar (PD-1); toolbar refresh
│   ├── LibraryPane.swift         # a feed's items in the middle column
│   └── Commands.swift            # NEW: Refresh Feeds ⌘R
└── KentoUITests/
    ├── Support/FixtureFeedServer.swift   # NEW: NWListener-based fixture server
    ├── iOS/FeedsUITests.swift            # NEW
    └── macOS/FeedsMacUITests.swift       # NEW
```

**Structure Decision**: This follows the existing layout: the rules in `kento-core`, parsing
and discovery in `kento-feed`, persistence in `kento-storage`, and HTTP plus FFI in a new
`kento-uniffi/src/feeds/` module. The Swift side adds a shared `Features/Feeds` folder, and
each platform's placement and background wiring stay in `Kento/iOS` and `Kento/macOS`.
`KentoUITests/Support` must be added to the UI test target's sources in `project.yml` for
both platforms.

## Complexity Tracking

No constitution violations.

## Architecture decisions

- [ADR-037](../../docs/adr/037-feed-fetching-in-the-app.md) (Accepted 2027-01-01) covers bounded
  requests, the database never held across the network, the offline rule, stored backoff,
  soft unsubscribe, and one item per link. Accepted with this plan; listed in the AGENTS.md ADR
  table (Content row).

### PD-1: Where the feed list lives

- **Options**:
  - iPhone, A: a fifth tab, **Feeds**.
  - iPhone, B: a **Feeds** button in the Inbox toolbar that pushes the feed list.
  - Mac: a **Feeds** section in the sidebar, listing folders and feeds. Choosing a feed shows
    its items, and an **All Feeds** row opens the feed list.
- **Recommendation**: B on iPhone, which keeps the four tabs #254 will design around; the
  sidebar section on Mac.
- **Status**: Decided 2027-01-01 by the maintainer, from the mockups:
  - iPhone B, with an icon-only **Feeds** button beside Filter in the Inbox navigation bar.
    Its VoiceOver label is "Feeds".
  - Under the Inbox title, a line "{n} feeds couldn't update" shows when any feed is failing,
    and opens the feed list filtered to the failing feeds.
  - Tapping a feed on iPhone shows that feed's items, as choosing one does on Mac.
  - Mac: the sidebar section.

  Mockups: [placement](mockups/pd1-placement.png) and
  [feed screens](mockups/feed-screens.png). These are placement and flow references; the
  visual design comes with #254. The [UI contract](contracts/feeds-ui.md) is updated to match.

## Data, security, and recovery design *(mandatory)*

- **Migrations and compatibility**:
  - V18 only adds things: three nullable or defaulted columns, one index, and one table. It
    keeps every row. Existing feeds keep `needs_first_fetch = 0`, so D1 doesn't re-run for
    them.
  - Backups gain `feed_skipped_entries.json`, which is optional when reading, and `Feed`'s
    new fields take serde defaults, so backups from before V18 restore.
  - Backups made after V18 carry schema 18 and are refused by older builds, as the existing
    rule requires (`crates/kento-storage/src/backup.rs:431`).
  - `feed_skipped_entries` joins `REPLACED_TABLES` (`crates/kento-storage/src/restore.rs:18`),
    so restore and undo replace it with the library (ADR-035).
  - No change to the export `schema_version`, the sync wire format, or the encrypted backup
    envelope.
- **Failure and interruption handling**:
  - Each feed's result, meaning its items, skipped entries, validators, health, and backoff, is
    one transaction.
  - If the system ends the app, SQLite rolls back the open transaction, and completed feeds
    stay.
  - Cancel stops new requests and new applies, and a request in flight waits at most 30 s.
  - A restore commit or undo increments the generation and cancels the refresh; stale results
    are discarded.
  - Unsubscribe is one transaction.
  - Subscribe writes only after its fetch and parse succeed, and re-checks the generation
    first.
  - A fault-injection stage, `feed_apply`, in the existing `fault-injection` feature, proves
    the transaction is atomic.
  - An offline run writes nothing to any feed.
  - An import running during a refresh (spec edge case) can't happen yet: the app has no
    importer. #253 must verify it when it adds one.
- **Security boundaries**:
  - Only `http` and `https`, with bounded time, size, and redirects.
  - No cookies, credentials, or referrer.
  - Fetched bytes are parsed in Rust, and feed content is stored as text. HTML sanitisation
    for display is unchanged: the reader shows extracted text.
  - Nothing new crosses the FFI except the records in the contract, and no secrets are
    involved.
  - Logs hold the feed's host and status only.
- **Unchanged guarantees**:
  - R-01 and R-02: a fresh install with no network opens with no prompts.
  - Share capture's ingest and dedupe stay as they are.
  - Spec 001's restore and undo guarantees hold, and a refresh never blocks or corrupts a
    restore.
  - The existing relay `background_refresh` and `configure_sync` are untouched.
  - Dormant crates are unchanged. The developer CLI keeps building: `list_feeds` changes to
    exclude unsubscribed feeds, which is its correct meaning.

## Verification *(mandatory)*

Crate test filters are named here. The implementation fills in the Result and Evidence
columns. "Blocked" means it needs real devices, which are deferred until enrollment (#263).

| Criterion | Command or procedure | Result | Evidence |
| --- | --- | --- | --- |
| FR-001 | `cargo test -p kento-uniffi --all-features --test feeds subscribe_feed_address`; UI `FeedsUITests.testSubscribeByFeedAddress`, `FeedsMacUITests.testSubscribe` | Pass | `--test feeds subscribe_feed_address` passed (rss, atom, json); `FeedsUITests.testSubscribeByFeedAddress` and `FeedsMacUITests.testSubscribe` passed in `./scripts/ui-checks.sh FeedsUITests` (6 passed) and the Mac `-only-testing:KentoUITests/FeedsMacUITests` run (3 passed), 2027-01-01 |
| FR-002 | `cargo test -p kento-feed discover`; `--test feeds subscribe_site`; UI `FeedsUITests.testChooseAmongSeveralFeeds` | Pass | `cargo test -p kento-feed discover` passed (9 tests); `--test feeds subscribe_site` passed (one, one with base href, several, none); `FeedsUITests.testChooseAmongSeveralFeeds` passed (three candidates, the followed one marked "Subscribed" and disabled) |
| FR-003 | `--test feeds subscribe_same_address_is_refused`, `subscribe_redirect_to_existing_is_refused` | Pass | Both tests passed in `cargo test -p kento-uniffi --all-features --test feeds` |
| FR-004 | `--test feeds first_fetch_keeps_newest_20`, `skipped_entries_never_added_later` | Pass | Both tests passed in `cargo test -p kento-uniffi --all-features --test feeds` |
| FR-005 | `--test feeds subscribe_errors`; UI inline error check | Pass | `subscribe_errors_{offline,http,not_a_feed,too_large,invalid_address}` passed; `FeedsUITests.testOfflineSubscribeMessage` passed: "kento needs a connection to subscribe." inline, no alert, the field still editable |
| FR-006 | `cargo test -p kento-storage unsubscribe_keeps_acted_on_items` (each kept condition), `unsubscribe_removes_untouched`; UI `testUnsubscribeKeepsTaggedItem` | Pass | `cargo test -p kento-storage feed_tests` passed: `unsubscribe_keeps_acted_on_items` (moved, read, highlighted, noted, tagged, collected) and `unsubscribe_removes_untouched`; `FeedsUITests.testUnsubscribeKeepsTaggedItem` passed (the tagged item stays with its source label; 20 → 1 documents) and `FeedsMacUITests.testUnsubscribe` passed |
| FR-007 | `cargo test -p kento-storage feeds_list_with_folders`; UI feed list shows folder groups (fixture library with folders) | Pass (Rust); UI partial | `feeds_list_with_folders` passed; the app groups by folder (`FeedGrouping`), but no UI check covers folders: the app can't create a folder yet (no folder editing or OPML import), so a fixture library with folders would need a restore fixture; feeds without a folder are checked in every feed UI test |
| FR-008 | `cargo test -p kento-core feed_schedule::automatic`; UI launch and foreground triggers (items appear after relaunch against the fixture server) | Pass | `cargo test -p kento-core feed_schedule` passed (9 tests, including `automatic_*`); `--test feeds automatic_skips_recently_checked` passed; UI: `FeedsMacUITests.testRefreshCommand` (⌘R adds a new entry once) and `FeedsUITests.testOfflineRefreshShowsNoDialog` (pull to refresh, relaunch, foreground) passed; launch and foreground call `refresh_feeds(Automatic)` only with a satisfied `NWPathMonitor` path (no UI check adds items on launch, because a fresh subscription is within the 15-minute rule) |
| FR-009 | `cargo test -p kento-core feed_schedule::one_feed_ignores_backoff`; `--test feeds refresh_one_feed_in_backoff` | Pass | `one_feed_ignores_backoff` and `--test feeds refresh_one_feed_in_backoff` passed |
| FR-010 | `--test feeds conditional_get_sends_validators_and_handles_304` | Pass | Passed in `cargo test -p kento-uniffi --all-features --test feeds`: `If-None-Match` and `If-Modified-Since` sent, 304 counted as not modified |
| FR-011 | `--test feeds no_duplicate_on_refresh`, `link_already_in_library_is_skipped` | Pass | Both tests passed in `cargo test -p kento-uniffi --all-features --test feeds` |
| FR-012 | `cargo test -p kento-core feed_schedule::backoff`; `--test feeds retry_after_429` | Pass | `backoff_doubles_to_24h`, `retry_after_wins_capped`, `--test feeds retry_after_429` and `retry_after_http_date` passed |
| FR-013 | `--test feeds one_failing_feed_does_not_stop_others` | Pass | Passed in `cargo test -p kento-uniffi --all-features --test feeds` |
| FR-014 | `--test feeds offline_run_changes_no_health`; quickstart §4 step 5 (no dialog) | Pass | `offline_run_changes_no_health` and `offline_run_writes_nothing` passed; `FeedsUITests.testOfflineRefreshShowsNoDialog` passed: with the fixture server stopped, pull to refresh shows "Offline: showing what's already here", no alert, no "Failing"; relaunch and return to the foreground show no alert. Airplane mode on a real device: Blocked: deferred until the Apple Developer enrollment (#263) |
| FR-015 | `cargo test -p kento-storage apply_failure_then_success_clears_health`; UI `testFailingFeedShowsReason` | Pass | `cargo test -p kento-storage apply_failure_then_success_clears_health` passed; `--test feeds health_reasons_in_plain_words` passed; `FeedsUITests.testFailingFeedShowsReason` passed ("Failing" and "localhost says this feed no longer exists (404).") |
| FR-016 | `--test feeds database_not_held_during_fetch` | Pass | Passed: `inbox()` returned in under 100 ms while the server stalled 500 ms |
| FR-017 | `--test feeds cancel_keeps_completed_feeds`, `restore_during_fetch_discards_results` | Pass | Both tests passed in `cargo test -p kento-uniffi --all-features --test feeds` |
| FR-018 | Build check: iOS `Info.plist` has the BGTask id (quickstart §2); by hand, trigger the task from the debugger on the Simulator (`_simulateLaunchForTaskWithIdentifier:`) and see the status line update | Partial | Build check passed: `plutil -p` on the built `Debug-iphonesimulator/Kento.app/Info.plist` shows `BGTaskSchedulerPermittedIdentifiers` = `com.kafkade.kento.feed-refresh` and `UIBackgroundModes` = `fetch` (the partial `Kento/iOS/Info-iOS.plist` merges; no fallback needed); the Mac app has neither key. Triggering the task from the debugger was not done (it needs an interactive LLDB session). On a device: Blocked: deferred until the Apple Developer enrollment (#263) |
| FR-019 | `--test feeds timeout`, `too_large`, `too_many_redirects`, `redirect_loop` | Pass | `timeout` (delay and slow body), `too_large`, `too_many_redirects`, and `redirect_loop` passed in `cargo test -p kento-uniffi --all-features --test feeds` |
| FR-020 | `--test feeds refuses_non_http_schemes`, `sends_no_cookies_or_referer` (request log) | Pass | `refuses_non_http_schemes` and `sends_no_cookies_or_referer` passed (request log: no `Cookie`, no `Referer`, `User-Agent: kento/…`) |
| FR-021 | Review: the only `reqwest` call sites in `crates/kento-uniffi/src/feeds/` are feed and discovery fetches (grep in the PR) | Pass | `grep -rn "reqwest\|\.get(\|\.send(" crates/kento-uniffi/src/feeds`: one HTTP call site, `feeds/fetch.rs:221` (`client.get`) and `:228` (`.send()`), reached from subscribe (`feeds/mod.rs:430`, feed or discovery page) and refresh (`feeds/refresh.rs:248`); the other matches are header-map, hash-map, and channel calls |
| SC-001 | Quickstart §4 step 1, timed, on the Simulator and the Mac; on a real iPhone: Blocked (enrollment) | Pass (Simulator, Mac); device Blocked | Fixture feed through the UI, typing included: 5.2 s on the iPhone Simulator (`testSubscribeByFeedAddress`), 5.1–5.3 s on the Mac (`FeedsMacUITests.testSubscribe`). Real feed `https://blog.rust-lang.org/feed.xml` through the Simulator UI (a one-off UI test, not kept): "Subscribed to Rust Blog: 10 new items" 5.6 s after tapping Subscribe, typing included; on the Mac host through KentoKit: 0.08 s. Real iPhone: Blocked: deferred until the Apple Developer enrollment (#263) |
| SC-002 | Quickstart §4 step 4 with 50 feeds, timed | Not done | No 50-feed library was timed by hand. Nearest evidence: the Rust `scale_500_feeds` refresh of 500 fixture feeds takes 6.5 s (SC-003 row); on the Simulator, two pulls to refresh on a real feed each finished within 10 s of the gesture and added nothing (quickstart §4 step 4) |
| SC-003 | `cargo test -p kento-uniffi --all-features --test feeds -- --ignored scale_500_feeds`; quickstart §4 step 9 | Pass (Rust); by hand not done | `cargo test -p kento-uniffi --all-features --test feeds -- --ignored scale_500_feeds --nocapture` passed three times (debug build, 500 feeds, 10,000 items): slowest `inbox()` 65–67 ms, slowest `search()` 78–83 ms during a 6.5 s refresh; each entry added once. Quickstart §4 step 9 (by hand, many feeds) was not done |
| SC-004 | `--test feeds no_duplicate_on_refresh`, `conditional_get_sends_validators_and_handles_304` | Pass | `no_duplicate_on_refresh` and `conditional_get_sends_validators_and_handles_304` passed |
| SC-005 | Quickstart §4 step 5 (0 dialogs across launch, foreground, and pull) | Pass (Simulator); device Blocked | `FeedsUITests.testOfflineRefreshShowsNoDialog`: 0 alerts after pull to refresh, relaunch, and return to the foreground, with every feed unreachable; the real-feed Simulator run: 0 alerts after two pulls. No alert exists in the feed code for refresh outcomes. Real device in airplane mode: Blocked: deferred until the Apple Developer enrollment (#263) |
| SC-006 | UI `testFailingFeedShowsReason` asserts the text "Failing" and the reason (not colour) | Pass | `FeedsUITests.testFailingFeedShowsReason` passed: the row's label has "Failing" and "localhost says this feed no longer exists (404)."; the symbol is `exclamationmark.triangle` |
| SC-007 | `--test feeds cancel_keeps_completed_feeds`; `cargo test -p kento-storage --features fault-injection --test feed_apply_faults` (`KENTO_FAULT_AT=feed_apply`) | Pass | `cancel_keeps_completed_feeds` passed; `cargo test -p kento-storage --features fault-injection --test feed_apply_faults` passed (`apply_is_atomic`: the child aborted inside the transaction, and the feed row, items, and skipped entries were unchanged) |
| N-05 (no regression) | CI *Build & test* (iOS Simulator and macOS builds, `swift test`) | Pass (local) | Local, 2027-01-01: iOS Simulator and ad-hoc macOS builds with the CI flags succeeded; `swift test` 45 passed; `./scripts/ui-checks.sh` (all iPhone UI checks) 19 passed; Mac `-only-testing:KentoUITests` 4 passed (`MacSmokeUITests` and `FeedsMacUITests`). CI itself runs with the PR |

## Revisions

- 2027-01-01: PD-1 decided (iPhone B with an icon-only button, the Inbox's failing-feeds line,
  tap a feed to see its items; Mac sidebar). Adds `Library.items_in_feed` to the FFI contract.
  Mockups in `mockups/`.
- 2027-01-01: Fixes from `/speckit-analyze`, with no change of design:
  - U1: `Feed` gains `last_successful_fetch_at` (T005, T006).
  - C1: folder citations in T015 and T017.
  - U2: reused and changed GUIDs are documented under "Entry key", with tests.
  - E1: a test that unsubscribing during a refresh adds nothing.
  - I1: the atomicity test lives in `crates/kento-storage/tests/feed_apply_faults.rs`.
  - E2: import during refresh is left to #253.
  - A1: an offline run writes nothing.
  - I2: the storage tests are in a `feed_tests` module, and quickstart's filters match.
  - I3: the source tree is complete.
  - I4: [P] tasks that wait for the facade say so.
  - I5: proper plurals.
- 2027-01-01: Details settled while implementing #250a, with no change of design:
  - Redirects are followed by hand instead of through `reqwest`'s policy. This gives one
    deadline for the whole chain and a record of whether every hop was permanent; a loop
    reports "too many redirects".
  - `kento_feed::parse_feed_as_published` keeps an entry's own GUID. feed-rs makes up ids
    when an entry has none, which would break the entry key.
  - `kento_feed::html_to_text` stores feed HTML as plain text.
  - `parse_feed` now prefers an `alternate` link, or one without `rel`.
  - `kento-feed` uses `url`, already in the workspace.
  - `Database::subscribe_feed` inserts or revives a feed and applies its first fetch in one
    transaction.
  - `restore_backup` takes the skipped entries, so a restore stays one transaction.
  - Subscribing through temporary redirects stores the address the reader typed.
  - Source labels and the sync baseline use `list_all_feeds`.
  - The scale test uses a fixed 20 ms delay.
  - The dormant `kento-server` no longer compiles; `Feed` gained fields, and dormant crates may
    drift (AGENTS.md).
- 2027-01-01: CI on Windows (#306) showed a connect that times out was reported as "took too
  long" rather than offline. A connection that was never made is now offline (research R4's
  definition), whether it was refused or timed out. Test `connect_timeout_counts_as_offline`.

- 2027-01-01: Details settled while implementing #250b, with no change of design:
  - The iPhone feed list is pushed through `Kento/iOS/Features/Feeds/FeedListScreen.swift`, which
    adds **+** and the subscribe sheet around the shared `FeedListView`.
  - Shared helpers `FeedGrouping.swift` (folder groups) and `FeedStatusLine.swift`; Copy
    Address goes through a `Clipboard` in `Kento/iOS/App` and `Kento/macOS/App`, so
    `Kento/Shared` uses no UIKit or AppKit (R-13). `Kento/iOS/App/Commands.swift` is the no-op
    iPhone side of the commands modifier.
  - The partial `Kento/iOS/Info-iOS.plist` merges with the generated plist (R12 confirmed; no
    fallback).
  - The UI tests reuse the Rust feed fixtures (`crates/kento-uniffi/tests/fixtures/feeds`),
    copied into the test bundle as `feeds/`. The Mac test runner is sandboxed, so
    `KentoUITests/KentoUITests-macOS.entitlements` adds `network.server` for the fixture
    server.
  - `NoFeedFound` shows the contract's "kento didn't find a feed at this address." rather than
    the facade's message; `Offline` shows "kento needs a connection to subscribe.".
  - "{n} feeds couldn't update" counts the feeds whose stored health is failing, so the feed
    list and the Inbox line agree and survive a relaunch.
  - **Refresh Feeds** (⌘R) is in the View menu. A refresh is cancelled whenever the scene
    leaves `.active` (including `.inactive`).
  - The empty Inbox sits in a scroll view, so pull to refresh works on it.
  - Added UI checks beyond the task list: `testOfflineSubscribeMessage` (named in the UI
    contract) and `testOfflineRefreshShowsNoDialog` (FR-014, SC-005).

## Approval

| Date | Gate | Decision |
| --- | --- | --- |
| 2027-01-01 | Plan | Approved by the maintainer, with ADR-037 accepted. PD-1 to be decided from mockups before tasks. Implementation not yet authorized. |
| 2027-01-01 | Implementation | Authorized by the maintainer (`/speckit-implement`). Work proceeds as #250a (Rust) then #250b (Swift). |
