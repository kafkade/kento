---
description: "Tasks for spec 002: subscribe to feeds and refresh them on iPhone and Mac"
---

# Tasks: Subscribe to feeds and refresh them on iPhone and Mac

**Input**: Design documents from `specs/002-feed-subscribe-refresh/`: [plan.md](plan.md),
[spec.md](spec.md), [research.md](research.md), [data-model.md](data-model.md),
[contracts/ffi-feeds.md](contracts/ffi-feeds.md), [contracts/feeds-ui.md](contracts/feeds-ui.md),
[quickstart.md](quickstart.md), mockups in [mockups/](mockups/).

**Prerequisites**: spec accepted, plan and ADR-037 approved, PD-1 decided (all 2027-01-01).
Implementation needs its own authorization.

**Tests**: Included. The plan's Verification table names a check for every FR and SC, so
each story starts with its tests, which should fail before the implementation.

**Organization**: One phase per user story, in the spec's priority order. Each task ends with
the PR it belongs to, following the roadmap's split of #250:

- **(#250a)**: Rust, the migration, the FFI, and their tests.
- **(#250b)**: Swift, XcodeGen, and the UI checks.

PR #250a merges first, and #250b builds on it.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1–US4)

## Path conventions

- Rust crates: `crates/<crate>/src/`, integration tests in `crates/kento-uniffi/tests/`.
- The Apple app: `apps/ios/` (`Kento/Shared`, `Kento/iOS`, `Kento/macOS`, `KentoKit`,
  `KentoUITests`). Regenerate the project with `(cd apps/ios && xcodegen generate)`; never edit
  `Kento.xcodeproj`.

---

## Phase 1: Setup (shared infrastructure)

**Purpose**: Dependencies and test scaffolding.

- [x] T001 Add `reqwest` and `url` (`workspace = true`, no new features) to `[dependencies]` in crates/kento-uniffi/Cargo.toml and `scraper` (`workspace = true`) to crates/kento-feed/Cargo.toml. Add a `test-support` feature to crates/kento-uniffi/Cargo.toml that later tasks use to inject a test `FetchPolicy`. Confirm `Cargo.lock` gains no new packages, and run `cargo deny --manifest-path crates/kento-uniffi/Cargo.toml --locked check licenses sources` (#250a) (verified: Cargo.lock gains only dependency edges (scraper, url on kento-feed; reqwest, url on kento-uniffi), no new packages; `cargo deny --manifest-path crates/kento-uniffi/Cargo.toml --locked check licenses sources` → licenses ok, sources ok)
- [x] T002 [P] Create the scripted fixture HTTP/1.1 server in crates/kento-uniffi/tests/support/fixture_server.rs, with crates/kento-uniffi/tests/support/mod.rs (research R13). It is built on `std::net::TcpListener` and a thread. It must support: (verified: used by every test in `cargo test -p kento-uniffi --all-features --test feeds`)
  - per-path responses with a status, headers, and body;
  - a delay before the headers, and a slow body;
  - redirect chains, including loops;
  - a request log that records the method, path, and headers (so tests can assert `If-None-Match`, `If-Modified-Since`, `Cookie`, and `Referer`);
  - swapping a path's response between requests;
  - a helper that returns an address whose port refuses connections (for "offline").

  No new dependencies (#250a)
- [x] T003 [P] Add the feed fixtures in crates/kento-uniffi/tests/fixtures/feeds/ (#250a): (verified: served by `--test feeds` (subscribe_feed_address_*, first_fetch_keeps_newest_20, subscribe_site_*))
  - `rss-30.xml`: 30 dated entries, with GUIDs;
  - `atom.xml`;
  - `feed.json` (JSON Feed);
  - `undated.xml`: no dates;
  - `no-guid.xml`: links only;
  - `site-one.html`, `site-several.html` (3 feeds), and `site-none.html`;
  - `base-href.html`: relative `href`s under `<base>`;
  - `not-a-feed.txt`.

---

## Phase 2: Foundational (blocking prerequisites)

**Purpose**: The schema, the model, the pure rules, the fetch layer, and the transactional
apply that every story uses.

**⚠️ CRITICAL**: No user story work can begin until this phase is complete.

- [x] T004 Write crates/kento-storage/migrations/V18__feed_subscriptions.sql exactly as data-model.md "Migration V18" specifies. It adds `Feed.unsubscribed_at`, `Feed.next_attempt_at`, `Feed.needs_first_fetch`, the `idx_feeds_active` index, and the `feed_skipped_entries` table (data-model.md `Skipped entry.feed_id`, `Skipped entry.entry_key`). Add a migration test in crates/kento-storage/src/db.rs: a V17 library with feeds upgrades, and existing rows get `unsubscribed_at` NULL, `next_attempt_at` NULL, and `needs_first_fetch = 0` (#250a) (verified: cargo test -p kento-storage feed_tests (v17_library_upgrades_to_v18) passed)
- [x] T005 Add `unsubscribed_at: Option<OffsetDateTime>`, `next_attempt_at: Option<OffsetDateTime>`, `needs_first_fetch: bool`, and `last_successful_fetch_at: Option<OffsetDateTime>` to `kento_core::model::Feed` in crates/kento-core/src/model.rs. Each takes `#[serde(default)]`, per data-model.md `Feed.unsubscribed_at`, `Feed.next_attempt_at`, `Feed.needs_first_fetch`, and `Feed.last_successful_fetch_at`. The column already exists (V2), but the model never carried it. Correct the doc comment on `last_fetched_at` to "last attempt, successful or not" (data-model.md `Feed.last_fetched_at`). Update every `Feed { … }` constructor in the alpha crates and in crates/kento-cli/src/main.rs, so `cargo check --all-features` and `cargo check -p kento-cli` pass (#250a) (verified: `cargo check --all-features` and `cargo test -p kento-cli --all-features` passed)
- [x] T006 Map the new columns in crates/kento-storage/src/db.rs (#250a): (verified: cargo test -p kento-storage feed_tests (new_columns_round_trip, list_feeds_is_active_only_and_list_all_feeds_is_every_row) passed)
  - `insert_feed`, `get_feed`, `get_feed_by_url`, and `row_to_feed` read and write them, including `last_successful_fetch_at` (data-model.md `Feed.last_successful_fetch_at`); `get_feed_by_url` also returns unsubscribed rows, because `Feed.url` stays unique (data-model.md `Feed.url`).
  - `list_feeds` returns active feeds only (`unsubscribed_at IS NULL`).
  - Add `list_all_feeds` for the backup.
  - Keep `feed_health` on active feeds.
  - Add tests for each.
- [x] T007 [P] Create crates/kento-core/src/feed_schedule.rs, exported from crates/kento-core/src/lib.rs, with the pure rules from data-model.md "Rules" and research R5 and R6. It has no I/O. (verified: cargo test -p kento-core feed_schedule passed, 9 tests)
  - `RefreshTrigger { Automatic, AllFeeds, OneFeed }`;
  - `is_due(feed, trigger, now)`, which uses `Feed.last_fetched_at`, `Feed.next_attempt_at`, and `Feed.unsubscribed_at`;
  - `backoff_after(failures, attempt_at, retry_after)`;
  - `select_first_fetch(entries, limit)`, returning keep and skip.

  Add unit tests in the same file. Each trigger gets a test named `automatic_*`, and the other tests are `one_feed_ignores_backoff`, `backoff_doubles_to_24h`, `retry_after_wins_capped`, and `first_fetch_orders_dated_then_undated` (#250a)
- [x] T008 [P] Back up and restore the new table (#250a): (verified: cargo test -p kento-storage backup (tests/feed_backup.rs) and --test restore_tables passed)
  - In crates/kento-storage/src/backup.rs, write `feed_skipped_entries.json`, and make it optional when reading. Back up feeds with `list_all_feeds`, so unsubscribed feeds keep their labels.
  - Add `feed_skipped_entries` to `REPLACED_TABLES` in crates/kento-storage/src/restore.rs.
  - Tests: a round trip with an unsubscribed feed and skipped entries; a backup fixture from before V18 restores with defaults; and the existing test that every library table is covered by restore still passes.
- [x] T009 Create crates/kento-uniffi/src/feeds/fetch.rs with the fetch policy from research R3 (#250a): (verified: cargo test -p kento-uniffi --all-features --lib feeds:: passed, 3 tests; `--test feeds` timeout/too_large/redirect tests passed)
  - `FetchPolicy` (limits; `Default` is the production values) and one blocking `reqwest::Client` per policy. It keeps no cookies, sends no `Referer`, and sends `User-Agent: kento/<version> (+https://github.com/kafkade/kento)` and a feed-first `Accept`.
  - A redirect policy that allows at most 5 hops, refuses targets other than `http` and `https`, and records whether every hop was permanent.
  - A counting body reader that enforces the size limit.
  - Scheme normalisation: add `https://` when the address has no scheme.
  - `FetchError` kinds (research R4), with the plain-words text from data-model.md "Failure reasons". Only the host and status appear, never the body.
  - Parsing of `Retry-After` in seconds or as an HTTP date.
  - Expose a way to override the policy, for example `Library::set_fetch_policy_for_tests`, only under the `test-support` feature.
- [x] T010 Add refresh state to `Library` in crates/kento-uniffi/src/lib.rs (#250a): (verified: cargo test -p kento-uniffi --all-features --test feeds restore_during_fetch_discards_results passed)
  - a `generation: AtomicU64`, a `refresh_running: AtomicBool`, and a cancel flag;
  - register `mod feeds` (crates/kento-uniffi/src/feeds/mod.rs), with the records and enums from contracts/ffi-feeds.md "Records and enums": `FeedHealth`, `FeedSubscription`, `FeedFolderView`, `FeedCandidate`, `SubscribeOutcome`, `SubscribeError`, `RefreshTrigger`, `FeedFailure`, `FeedRefreshReport`, and `UnsubscribeSummary`.
  - In crates/kento-uniffi/src/restore.rs, increment `generation` and set the cancel flag in `commit` and `undo_last_restore`.
- [x] T011 Add `Database::apply_feed_fetch` in crates/kento-storage/src/db.rs, as data-model.md "Apply a fetch result" specifies: one transaction per feed. (verified: cargo test -p kento-storage feed_tests passed (17 tests); cargo test -p kento-storage --features fault-injection --test feed_apply_faults passed)
  - **Success:** the *keep/skip* split when `Feed.needs_first_fetch` is set, with the skip keys going to `feed_skipped_entries`. Then the entry-key dedupe (data-model.md `Feed item` "Entry key": GUID, else canonical link; entries with neither are dropped). An entry whose link is already in the library is skipped. Then it inserts `content_items` and `feed_item_meta`, and updates `Feed.etag`, `Feed.last_modified_header`, `Feed.error_count`, `Feed.last_error`, `Feed.last_fetched_at`, `Feed.last_successful_fetch_at`, `Feed.next_attempt_at`, `Feed.needs_first_fetch`, and the optional new `Feed.url`.
  - **Not modified:** handled as a success with no entries.
  - **Failure:** updates the health fields.
  - **Nothing to do:** when the feed is missing or unsubscribed.

  Add `kento_storage::fault::hit("feed_apply")` inside the transaction. Put the unit tests in a `feed_tests` module in crates/kento-storage/src/db.rs: `apply_failure_then_success_clears_health`, a dedupe test (by GUID and by link), a link-collision skip, and a first fetch that writes the skipped entries. Put `apply_is_atomic` in crates/kento-storage/tests/feed_apply_faults.rs (feature `fault-injection`, `KENTO_FAULT_AT=feed_apply`). It re-runs its own test binary as a child process that aborts at the fault, following crates/kento-uniffi/tests/restore_faults.rs, then checks that the feed is untouched (#250a)

**Checkpoint**: `cargo test --all-features` passes; the foundation is ready.

---

## Phase 3: User Story 1: Subscribe to a feed and see its items (Priority: P1) 🎯 MVP

**Goal**: Subscribe by feed address on iPhone and Mac; the feed's newest 20 entries appear in
the inbox, labelled with the feed's title.

**Independent Test**: On a fresh library, subscribe to the RSS, Atom, and JSON Feed fixtures by
address. Each adds at most 20 inbox items, labelled with its title, and they stay after a
relaunch in airplane mode. Subscribing twice is refused.

### Tests for User Story 1

- [x] T012 [P] [US1] Write the subscribe tests in crates/kento-uniffi/tests/feeds.rs, against the fixture server with a short test `FetchPolicy` (#250a): (verified: cargo test -p kento-uniffi --all-features --test feeds passed)
  - `subscribe_feed_address_{rss,atom,json}`;
  - `subscribe_same_address_is_refused` and `subscribe_redirect_to_existing_is_refused`;
  - `first_fetch_keeps_newest_20`, with `rss-30.xml` and `undated.xml`;
  - `subscribe_errors_{offline,http,not_a_feed,too_large,invalid_address}`;
  - `refuses_non_http_schemes` and `sends_no_cookies_or_referer`;
  - `timeout`, `too_large`, `too_many_redirects`, and `redirect_loop`;
  - `resubscribe_revives_row`.

### Implementation for User Story 1

- [x] T013 [US1] Add `Database::resubscribe_feed` in crates/kento-storage/src/db.rs. It clears `Feed.unsubscribed_at`, `Feed.etag`, and `Feed.last_modified_header`, and sets `Feed.needs_first_fetch` (data-model.md "States") (#250a) (verified: cargo test -p kento-storage feed_tests resubscribe_after_unsubscribe_applies_first_fetch passed; --test feeds resubscribe_revives_row passed)
- [x] T014 [US1] Implement `Library::subscribe` in crates/kento-uniffi/src/feeds/mod.rs, following the contracts/ffi-feeds.md "Subscribe" steps 1–5 and 7 (step 6, discovery, is US3): (verified: cargo test -p kento-uniffi --all-features --test feeds subscribe passed)
  - canonicalise entry links with `kento_extract::canonicalize_url` (research R7);
  - insert a new feed with `Feed.needs_first_fetch` set, or revive an unsubscribed one with `resubscribe_feed`;
  - apply the body through `apply_feed_fetch`;
  - re-check the generation before writing;
  - map each `FetchError` to `SubscribeError`.

  The database lock is never held while fetching (#250a)
- [x] T015 [US1] Implement `Library::feeds()` and `Library::feed_folders()` in crates/kento-uniffi/src/feeds/mod.rs (#250a): (verified: cargo test -p kento-uniffi --all-features --test feeds (feeds_sorted_case_insensitively, subscribe_feed_address_rss) passed)
  - sort by title, case-insensitive;
  - return each feed's folder from data-model.md `Feed.folder_id` (empty for feeds without a folder);
  - map `FeedSubscription.health` from data-model.md "Health shown to the reader";
  - return times as epoch milliseconds.
- [x] T016 [P] [US1] After T015, add `Date` accessors for `lastSuccessAtMillis` and `nextAttemptAtMillis`, and `FeedHealth.isFailing`, in apps/ios/KentoKit/Sources/KentoKit/Conveniences.swift. Add tests in apps/ios/KentoKit/Tests/ that check the generated types exist and the helpers work, with no network (#250b) (verified: `(cd apps/ios/KentoKit && swift test)` passed, 45 tests, including testFeedDateHelpersAndHealth and testFeedCallsWorkWithoutNetwork)
- [x] T017 [P] [US1] After T015, create the shared screens in apps/ios/Kento/Shared/Features/Feeds/ (#250b): (verified: iOS Simulator and ad-hoc macOS builds succeeded; FeedsUITests and FeedsMacUITests passed. Also adds FeedGrouping.swift, FeedStatusLine.swift)
  - `FeedListView.swift`: folder groups from data-model.md `Feed.folder_id`, with feeds whose `folder_id` is empty first, each group sorted by title, and an empty state "No feeds yet" with **Subscribe**;
  - `FeedRow.swift`: title and "Updated {relative time}" or "Not updated yet";
  - `SubscribeForm.swift`: the contracts/feeds-ui.md "Subscribe flow" steps 1–3, with the outcomes `Subscribed`, `AlreadySubscribed` (with **Show Feed**), `Offline`, `NotAFeed`, `HttpStatus`, `Unreachable`, `TooLarge`, and `InvalidAddress`, shown inline.

  The subscribe call runs in a detached task. The screens follow mockups/feed-screens.png, and use no UIKit-only or AppKit-only APIs.
- [x] T018 [US1] iPhone: add the icon-only **Feeds** button (VoiceOver label "Feeds") beside Filter in the navigation bar of apps/ios/Kento/iOS/Features/Inbox/InboxView.swift. It pushes `FeedListView`, whose **+** opens `SubscribeForm` as a sheet, per contracts/feeds-ui.md "Placement" and mockups/pd1-placement.png (#250b) (verified: FeedsUITests (6 tests) passed via `./scripts/ui-checks.sh FeedsUITests`; the list is pushed through Kento/iOS/Features/Feeds/FeedListScreen.swift)
- [x] T019 [US1] Mac, in apps/ios/Kento/macOS/RootView.swift (#250b): (verified: FeedsMacUITests.testSubscribe passed)
  - add a **Feeds** section after the Library places, with **All Feeds** (showing `FeedListView`) and each feed;
  - add a toolbar **Subscribe** button that opens `SubscribeForm` as a Mac sheet (see mockups/feed-screens.png);
  - extend `LibraryPlace` with `allFeeds` and `feed(id)`.
- [x] T020 [P] [US1] After T015, create apps/ios/KentoUITests/Support/FixtureFeedServer.swift, a Network framework `NWListener` serving the same kinds of fixtures as T003 from the test bundle. Add `KentoUITests/Support` and the fixture resources to the `KentoUITests` sources for both destinations in apps/ios/project.yml (#250b) (verified: every FeedsUITests and FeedsMacUITests case serves from it; the Rust fixtures folder is copied into the bundle as `feeds/`; the Mac runner needed KentoUITests/KentoUITests-macOS.entitlements with network.server)
- [x] T021 [US1] Add `FeedsUITests.testSubscribeByFeedAddress` in apps/ios/KentoUITests/iOS/FeedsUITests.swift, and `FeedsMacUITests.testSubscribe` in apps/ios/KentoUITests/macOS/FeedsMacUITests.swift. Each types the fixture server's `http://localhost:<port>/…` address, then checks the feed in the list and its items in the inbox. Run with `./scripts/ui-checks.sh FeedsUITests` (#250b) (verified: FeedsUITests.testSubscribeByFeedAddress passed (subscribe 5.2 s incl. typing, 20 documents, kept after relaunch with the server stopped); FeedsMacUITests.testSubscribe passed (5.3 s))

**Checkpoint**: US1 works alone. Subscribe, see the items, relaunch offline, and the items are
still there.

---

## Phase 4: User Story 2: New items arrive without asking (Priority: P1)

**Goal**: Refresh on launch, on foreground, on pull to refresh and ⌘R, and in the background on
iPhone. It uses conditional GET, backoff, and the offline rule; shows no dialogs; and never
holds the database during a fetch.

**Independent Test**: Against fixture feeds, add entries on the server and trigger each refresh
path. New entries appear exactly once, unchanged feeds get 304 and download no body, and an
offline refresh shows no dialog and changes no health.

### Tests for User Story 2

- [x] T022 [P] [US2] Write the refresh tests in crates/kento-uniffi/tests/feeds.rs (#250a): (verified: cargo test -p kento-uniffi --all-features --test feeds passed (50 passed, 1 ignored); `-- --ignored scale_500_feeds` passed)
  - `conditional_get_sends_validators_and_handles_304`;
  - `no_duplicate_on_refresh`, `link_already_in_library_is_skipped`, and `skipped_entries_never_added_later`;
  - `retry_after_429` and `one_failing_feed_does_not_stop_others`;
  - `offline_run_changes_no_health` and `refresh_one_feed_in_backoff`;
  - `automatic_skips_recently_checked`;
  - `database_not_held_during_fetch`: `inbox()` returns within 100 ms while the server stalls;
  - `cancel_keeps_completed_feeds` and `restore_during_fetch_discards_results`;
  - `permanent_redirect_updates_url` and `temporary_redirect_keeps_url`;
  - `second_refresh_reports_already_running`;
  - `changed_guids_same_links_add_nothing` and `reused_guid_is_seen` (data-model.md "Entry key");
  - `unsubscribe_during_refresh_adds_nothing`;
  - `offline_run_writes_nothing`: not even `last_fetched_at`;
  - `#[ignore] scale_500_feeds`: `inbox()` and `search()` stay under 100 ms during the refresh, and each entry is added once.

### Implementation for User Story 2

- [x] T023 [US2] Create crates/kento-uniffi/src/feeds/refresh.rs with the three steps from research R10 and R11 (#250a): (verified: cargo test -p kento-uniffi --all-features --test feeds passed; scale_500_feeds slowest inbox() 67 ms, search() 83 ms)
  1. **Plan:** lock the database briefly, read the active feeds, filter them with `feed_schedule::is_due`, and record the generation.
  2. **Fetch:** a worker pool with no lock, running 6 requests at once and at most 2 per host. It checks the cancel flag before each request and parses with `kento_feed::parse_feed`.
  3. **Apply:** lock once per feed, skip if the generation changed or the flag is set, and call `apply_feed_fetch`, with `backoff_after` giving `Feed.next_attempt_at` on failure.

  Apply the offline-run rule (research R4): when every attempted fetch was `Offline`, apply no health changes and set `offline: true`. Build the `FeedRefreshReport`.
- [x] T024 [US2] Expose `Library::refresh_feeds(trigger)` and `Library::cancel_feed_refresh()` in crates/kento-uniffi/src/feeds/mod.rs, as contracts/ffi-feeds.md describes. Only one refresh runs at a time: a second call returns `already_running: true`. An unknown `OneFeed` id yields a report with one failure. Run `./scripts/build-ios.sh` and confirm the generated Swift has the new API (#250a) (verified: ./scripts/build-ios.sh succeeded; kento_uniffi.swift has subscribe(address:), refreshFeeds(trigger:), cancelFeedRefresh(), FeedRefreshReport; KentoKit swift test passed, 43 tests)
- [x] T025 [US2] Create apps/ios/Kento/Shared/App/FeedRefresher.swift, owned by `AppEnvironment` in apps/ios/Kento/Shared/App/AppEnvironment.swift (#250b): (verified: builds; FeedsUITests.testOfflineRefreshShowsNoDialog and FeedsMacUITests.testRefreshCommand passed; the full iPhone UI suite, including the restore checks, passed)
  - It keeps one refresh in flight, in a detached task, and an `NWPathMonitor` that gates `Automatic` runs.
  - It publishes the status line state (updated time, offline, failing count).
  - When a run adds items, it posts `.kentoLibraryDidChange`.
  - It calls `cancelFeedRefresh()` when `isRestoring` turns true, and never starts while restoring.
  - It shows no alerts.
- [x] T026 [US2] Wire the triggers in apps/ios/Kento/Shared/App/KentoApp.swift (`LibraryRoot`) (#250b): (verified: testOfflineRefreshShowsNoDialog (pull on the feed list; relaunch and return to the foreground show no alert) passed; real-feed pulls on the inbox ran on the Simulator during T050)
  - `Automatic` after launch and when `scenePhase` becomes `.active`;
  - cancel when the phase leaves `.active`;
  - `.refreshable` runs `AllFeeds` on the iPhone inbox (apps/ios/Kento/iOS/Features/Inbox/InboxView.swift) and on `FeedListView`.
- [x] T027 [P] [US2] Mac refresh command: create apps/ios/Kento/macOS/Commands.swift, with a **Refresh Feeds** menu item (⌘R), and add a toolbar **Refresh** button in apps/ios/Kento/macOS/RootView.swift. Install the commands through a scene modifier that has a platform version in each of `Kento/iOS` and `Kento/macOS`, the iOS one a no-op, so apps/ios/Kento/Shared/App/KentoApp.swift stays platform-neutral (#250b) (verified: FeedsMacUITests.testRefreshCommand (⌘R adds the new entry once) passed; the command sits in the View menu)
- [x] T028 [US2] iPhone background refresh (research R12) (#250b): (verified: partial plist merged: `plutil -p` on the built Debug-iphonesimulator Kento.app shows BGTaskSchedulerPermittedIdentifiers = com.kafkade.kento.feed-refresh and UIBackgroundModes = fetch; the Mac app has neither. Triggering the task from the debugger was not done; device run Blocked: deferred until the Apple Developer enrollment (#263))
  - Create apps/ios/Kento/iOS/Info-iOS.plist with `BGTaskSchedulerPermittedIdentifiers` = `com.kafkade.kento.feed-refresh` and `UIBackgroundModes` = `fetch`, and set it as the iOS-only `INFOPLIST_FILE` in apps/ios/project.yml.
  - Create apps/ios/Kento/iOS/App/BackgroundRefresh.swift with `.backgroundTask(.appRefresh(…))`, which runs `Automatic` and calls `cancelFeedRefresh()` when the task is cancelled. It also submits a `BGAppRefreshTaskRequest` with `earliestBeginDate` one hour ahead when the app goes to the background.
  - Create the no-op apps/ios/Kento/macOS/App/BackgroundRefresh.swift.
  - Check that the built iOS `Info.plist` has both keys (quickstart §2). If Xcode doesn't merge the partial plist, use the fallback in research R12 and record it in the plan's Revisions.
- [x] T029 [US2] Add the status line to `FeedListView` in apps/ios/Kento/Shared/Features/Feeds/FeedListView.swift: "Updated just now" or a relative time, "Offline: showing what's already here", and "{n} feeds couldn't update", which opens a failing-only filter. When a refresh the reader started finishes, VoiceOver announces the status (contracts/feeds-ui.md "Feedback") (#250b) (verified: waitForStatus checks in FeedsUITests ("Subscribed to …", "Offline: showing what's already here") and testFailingFeedShowsReason (the Inbox line opens the failing-only filter) passed; the VoiceOver announcement uses AccessibilityNotification.Announcement and was not checked with VoiceOver on)

**Checkpoint**: US1 and US2 work. Feeds update on their own, quietly, and offline is silent.

---

## Phase 5: User Story 3: Subscribe from a website address (Priority: P2)

**Goal**: Subscribing with a site's address finds the feeds the page advertises. One is
subscribed directly; with several, the reader chooses.

**Independent Test**: With the fixture pages advertising 0, 1, and 3 feeds, subscribing by page
address offers exactly those feeds. A feed the reader already follows is marked and can't be
chosen.

### Tests for User Story 3

- [x] T030 [P] [US3] Write the unit tests for `discover` in crates/kento-feed/src/discover.rs: no feeds, one, several, relative `href`s, `<base href>`, each accepted `type`, duplicates removed, addresses other than `http`/`https` dropped, and document order kept (#250a) (verified: cargo test -p kento-feed discover passed, 9 tests)
- [x] T031 [P] [US3] Write `subscribe_site_{one,several,none}` and `candidates_mark_subscribed` in crates/kento-uniffi/tests/feeds.rs (#250a) (verified: cargo test -p kento-uniffi --all-features --test feeds subscribe_site candidates_mark_subscribed passed)

### Implementation for User Story 3

- [x] T032 [US3] Implement `kento_feed::discover(html, base_url) -> Vec<FeedCandidate>` in crates/kento-feed/src/discover.rs, as research R9 describes, and export it from crates/kento-feed/src/lib.rs (#250a) (verified: cargo test -p kento-feed discover passed)
- [x] T033 [US3] Add subscribe step 6 to `Library::subscribe` in crates/kento-uniffi/src/feeds/mod.rs. An HTML body runs discovery: (verified: cargo test -p kento-uniffi --all-features --test feeds (subscribe_site_one, subscribe_site_several, subscribe_site_none, candidates_mark_subscribed) passed)
  - no candidates: `NoFeedFound`;
  - one candidate: back to step 2 with its address, once only;
  - several: `ChooseFeed`, with `FeedCandidate.subscribed_feed_id` set for feeds the reader already follows. (#250a)
- [x] T034 [US3] Create apps/ios/Kento/Shared/Features/Feeds/CandidatePicker.swift and show it from `SubscribeForm` on `ChooseFeed`: (verified: FeedsUITests.testChooseAmongSeveralFeeds passed)
  - candidates show their title (or address) and address;
  - a candidate already followed is marked "Subscribed" and can't be chosen;
  - choosing one calls `subscribe` with its address.

  It follows mockups/feed-screens.png ("Choose a Feed") (#250b)
- [x] T035 [US3] Add `FeedsUITests.testChooseAmongSeveralFeeds` in apps/ios/KentoUITests/iOS/FeedsUITests.swift, using the `site-several` fixture (#250b) (verified: passed via `./scripts/ui-checks.sh FeedsUITests`)

**Checkpoint**: Site addresses work on both platforms.

---

## Phase 6: User Story 4: See how each feed is doing, and unsubscribe (Priority: P2)

**Goal**: A feed list grouped by folder, with each feed's health; tapping a feed shows its
items; and unsubscribe keeps what the reader acted on.

**Independent Test**: With fixture feeds that succeed, return 404, time out, and return invalid
content, the list shows each one's state in words. Unsubscribing removes untouched inbox items
and keeps tagged, read, highlighted, noted, and filed items, with their source label.

### Tests for User Story 4

- [x] T036 [P] [US4] Write the storage tests in the `feed_tests` module of crates/kento-storage/src/db.rs (#250a): (verified: cargo test -p kento-storage feed_tests passed)
  - `unsubscribe_keeps_acted_on_items`, with one case per kept condition in data-model.md "Unsubscribe": moved out of the inbox, read, highlighted, noted, tagged, or in a collection;
  - `unsubscribe_removes_untouched`;
  - `unsubscribe_keeps_source_label`;
  - `feeds_list_with_folders`;
  - `resubscribe_after_unsubscribe_applies_first_fetch`;
  - `items_in_feed_newest_first`.
- [x] T037 [P] [US4] Write `unsubscribe_summary_counts`, `items_in_feed_unknown_id`, and `health_reasons_in_plain_words` in crates/kento-uniffi/tests/feeds.rs. The last one checks that each `FetchError` kind stores the data-model.md "Failure reasons" text in `Feed.last_error` (#250a) (verified: cargo test -p kento-uniffi --all-features --test feeds (unsubscribe_summary_counts, items_in_feed_unknown_id, health_reasons_in_plain_words) passed)

### Implementation for User Story 4

- [x] T038 [US4] Add `Database::unsubscribe_feed` in crates/kento-storage/src/db.rs. It is one transaction, following data-model.md "Unsubscribe (D2)": it deletes the untouched items, sets `Feed.unsubscribed_at`, clears `Feed.next_attempt_at`, and returns the removed and kept counts. Also add `Database::list_items_in_feed(feed_id)`, newest first (#250a) (verified: cargo test -p kento-storage feed_tests (unsubscribe_*, items_in_feed_newest_first) passed)
- [x] T039 [US4] Implement `Library::unsubscribe` and `Library::items_in_feed` in crates/kento-uniffi/src/feeds/mod.rs, as contracts/ffi-feeds.md describes; an unknown id returns `NotFound` (#250a) (verified: cargo test -p kento-uniffi --all-features --test feeds unsubscribe_summary_counts items_in_feed_unknown_id passed)
- [x] T040 [US4] Show health in apps/ios/Kento/Shared/Features/Feeds/FeedRow.swift, following data-model.md "Health shown to the reader" and contracts/feeds-ui.md "Feed list" (#250b): (verified: FeedsUITests.testFailingFeedShowsReason passed: "Failing" and "localhost says this feed no longer exists (404).")
  - **Failing:** a warning symbol and the word "Failing", then the reason and "Last updated …"; never colour alone.
  - **Never updated:** "Not updated yet".
- [x] T041 [US4] Add the row actions **Refresh**, **Copy Address**, and **Unsubscribe…** (swipe and context menu on iPhone, context menu on Mac) in apps/ios/Kento/Shared/Features/Feeds/FeedListView.swift. **Unsubscribe…** asks for confirmation with the exact words in contracts/feeds-ui.md (#250b) (verified: testFailingFeedShowsReason (context menu Refresh) and testUnsubscribeKeepsTaggedItem (context menu Unsubscribe…, confirmation text) passed)
- [x] T042 [US4] Create apps/ios/Kento/Shared/Features/Feeds/FeedItemsView.swift. It lists `items_in_feed`, using `ItemRow` and the inbox's triage actions (#250b) (verified: builds; used from the feed list on iPhone (NavigationLink to FeedRoute.feed); not covered by a UI check)
- [x] T043 [US4] iPhone, in apps/ios/Kento/iOS/Features/Inbox/InboxView.swift and `FeedListView` (#250b): (verified: testFailingFeedShowsReason taps "1 feed couldn't update" in the Inbox and lands on the failing-only list)
  - tapping a feed pushes `FeedItemsView`;
  - the Inbox line "{n} feed(s) couldn't update" appears only when some feed is failing, and opens `FeedListView` filtered to the failing feeds (contracts/feeds-ui.md "Placement").
- [x] T044 [US4] Mac, in apps/ios/Kento/macOS/RootView.swift and apps/ios/Kento/macOS/LibraryPane.swift (#250b): (verified: FeedsMacUITests.testSubscribe (choosing the feed lists its items) and testUnsubscribe (sidebar context menu) passed)
  - the sidebar's Feeds section lists feeds without a folder, then folders with disclosure, then the feeds inside them;
  - a failing feed shows a warning symbol, with the VoiceOver label "{title}, failing";
  - choosing a feed lists its items in the middle column, with the reader on the right;
  - the feed has a context menu with the same actions as T041.
- [x] T045 [US4] Add `FeedsUITests.testFailingFeedShowsReason`, which asserts the text "Failing" and the reason, and `FeedsUITests.testUnsubscribeKeepsTaggedItem` in apps/ios/KentoUITests/iOS/FeedsUITests.swift. Add `FeedsMacUITests.testUnsubscribe` in apps/ios/KentoUITests/macOS/FeedsMacUITests.swift (#250b) (verified: all three passed)

**Checkpoint**: All four stories work on iPhone and Mac.

---

## Phase 7: Polish and cross-cutting concerns

- [x] T046 Check that the developer CLI still builds and behaves with the changed `list_feeds` (active feeds only): `cargo test -p kento-cli --all-features`. Don't move the CLI onto the new fetch code (out of scope; ADR-037 Consequences) (#250a) (verified: cargo test -p kento-cli --all-features passed)
- [x] T047 [P] FR-021 review: confirm the only `reqwest` call sites in crates/kento-uniffi/src/feeds/ are the feed and discovery fetches (`grep -rn "reqwest\|\.get(\|\.send(" crates/kento-uniffi/src/feeds`), and record the result in the plan's Verification table (#250a) (verified: one HTTP call site, crates/kento-uniffi/src/feeds/fetch.rs:221 `client.get` and :228 `.send()`, reached from subscribe (feeds/mod.rs:430) and refresh (feeds/refresh.rs:248); other matches are header, map, and channel calls)
- [x] T048 Run the Rust gates: `cargo test --all-features`, `cargo clippy --all-features --all-targets -- -D warnings`, `cargo fmt --all --check`, and `RUSTUP_TOOLCHAIN=1.95 cargo check --all-features` (#250a) (verified: cargo test --all-features passed (802 passed, 0 failed, 3 ignored); clippy -D warnings, fmt --check, and RUSTUP_TOOLCHAIN=1.95 cargo check --all-features passed)
- [x] T049 Run the Apple gates: `./scripts/build-ios.sh`, `(cd apps/ios/KentoKit && swift test)`, `(cd apps/ios && xcodegen generate)`, then the iOS Simulator and ad-hoc macOS builds with the flags in .github/workflows/ci.yml. Then run the local UI checks, `./scripts/ui-checks.sh FeedsUITests` and the Mac `FeedsMacUITests`. Before the Mac UI run, check `ps` for another project's running `xcodebuild` UI tests (#250b) (verified: `./scripts/build-ios.sh` succeeded; `swift test` 45 passed; `xcodegen generate`; iOS Simulator and ad-hoc macOS builds with the CI flags succeeded; `./scripts/ui-checks.sh FeedsUITests` 6 passed; `./scripts/ui-checks.sh` (all) 19 passed; Mac `-only-testing:KentoUITests` 4 passed. Other projects' Simulator UI tests were running during two of the runs after the 20-minute wait; no run failed because of it)
- [ ] T050 Run quickstart.md §4 by hand on the Simulator and on the Mac, timing SC-001 and SC-002. Mark the real-device steps "Blocked: deferred until the Apple Developer enrollment (#263)" (#250b) (partly: on the Simulator through the UI, step 1 with `https://blog.rust-lang.org/feed.xml` took 5.6 s (10 items), step 3 showed "You already follow Rust Blog.", step 4 two pulls added nothing, with no alert; on the Mac host through KentoKit, steps 1–4 passed (step 2: `https://www.theverge.com` subscribed directly, 10 items). Step 5 done with an unreachable fixture server (`testOfflineRefreshShowsNoDialog`), not by turning the Mac's network off; steps 6–7 covered by `testFailingFeedShowsReason` (404 instead of localhost:9) and `testUnsubscribeKeepsTaggedItem`; step 8 by `FeedsMacUITests.testRefreshCommand`. Not done: steps 9 and 10 (need a large library and a restore during a refresh, by hand), SC-002 with 50 feeds. Real-device steps: Blocked: deferred until the Apple Developer enrollment (#263))

---

## Phase 8: Verification and documentation

- [x] TV01 Fill the plan's Verification table with each command, result, and evidence (verified: every FR, SC and N-05 row has a result; open rows are marked Partial, Not done, or Blocked)
- [x] TV02 Update directly related documentation and the changelog's Unreleased section: (done for #250b: CHANGELOG Added entry for feeds on iPhone and Mac, next to the schema 18 note from #250a; AGENTS.md "What exists today"; apps/ios/README.md feeds, background task identifier, FeedsUITests and FeedsMacUITests; `npx -y markdownlint-cli2@0.24.2` on them: 0 issues)
  - CHANGELOG.md: feeds on iPhone and Mac, with #250a and #250b, and a note that backups made at schema 18 need this build;
  - AGENTS.md "What exists today": feed subscribe and refresh are in the app; discovery is in `kento-feed`;
  - apps/ios/README.md: the feeds screens, the background task identifier, and `FeedsUITests`.
- [ ] TV03 Update the release contract or issue checklists only as far as the evidence supports (R-03 and R-04 in #250; the device steps stay open until the enrollment)

---

## Dependencies and execution order

### Phase dependencies

- **Setup (Phase 1)**: none.
- **Foundational (Phase 2)**: needs Setup; blocks every story.
  - T004 comes before T005, which comes before T006.
  - T007 needs T005; T008 needs T006; both can run in parallel with T009.
  - T010 needs T009.
  - T011 needs T004–T007.
- **US1 (Phase 3)**: needs Phase 2.
- **US2 (Phase 4)**: needs Phase 2. Its Swift tasks T025–T029 need T017 (the feed list) from US1.
- **US3 (Phase 5)**: needs US1's `subscribe` (T014) and `SubscribeForm` (T017).
- **US4 (Phase 6)**: needs Phase 2. Its Swift tasks need US1's screens (T017–T019).
- **Polish (Phase 7) and Verification (Phase 8)**: after the stories in scope.

### Within each story

Tests first (they should fail), then storage, then the facade, then KentoKit, then the shared
views, then each platform's placement, then the UI checks.

### PR split

- **#250a, Rust:** T001–T015, T022–T024, T030–T033, T036–T039, T046–T048.
- **#250b, Swift:** T016–T021, T025–T029, T034–T035, T040–T045, T049–T050.
- TV01–TV03 go with each PR, for its own part.

## Parallel opportunities

- Phase 1: T002 and T003.
- Phase 2: T007 (core) and T008 (backup), next to T009 (fetch).
- US1: T012 next to T013; T016, T017 and T020 once the facade (T014, T015) is built.
- US2: T022 next to T023; T027 next to T025.
- US3: T030 and T031 together, then T032 next to the Swift picker's layout (T034).
- US4: T036 and T037 together; T040, T042 next to each other.

### Parallel example: User Story 1

```bash
# Tests and storage together:
Task: "T012 subscribe tests in crates/kento-uniffi/tests/feeds.rs"
Task: "T013 Database::resubscribe_feed in crates/kento-storage/src/db.rs"

# After the facade builds (T014, T015), the Swift side in parallel:
Task: "T016 KentoKit conveniences and tests"
Task: "T017 FeedListView, FeedRow, SubscribeForm in Kento/Shared/Features/Feeds/"
Task: "T020 FixtureFeedServer for the UI tests"
```

## Implementation strategy

### MVP first (User Story 1)

1. Phase 1, then Phase 2.
2. Phase 3 (US1). **Stop and validate**: subscribe by feed address on the Simulator and the
   Mac, with the items in the inbox and kept offline.

### Incremental delivery

1. **#250a:** the Rust side of all four stories, with their tests. The CI *Check*, *Test*,
   *Clippy*, and *MSRV* jobs cover it, and *Build & test* proves the FFI still builds the app.
2. **#250b:** US1's screens, then US2's triggers and background, US3's picker, and US4's
   health, unsubscribe, and feed items, each validated with its UI check.
3. Each PR stages its work and proposes a commit; agents never commit (AGENTS.md Git policy).

## Notes

- [P] tasks touch different files and can run alongside each other. A [P] task that says "After T0xx" waits for that task first.
- Don't edit the generated `Kento.xcodeproj`, or files under `brand/`.
- Real-device checks are deferred until the Apple Developer enrollment (#263).

## Completion rules

- Tick a task only after its check passes, and note the evidence on the task line, for example
  `- [x] T012 … (verified: cargo test -p kento-uniffi --test feeds passed)`.
- If the implementation contradicts the plan, stop and propose a revision for the plan's
  "Revisions" section instead of changing the design silently.
- Follow the repository's Git policy. Never commit: when a phase of tasks is done, stage it and
  propose a commit as `/speckit-git-commit` describes.
