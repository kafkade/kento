# Quickstart: validate feed subscribe and refresh

How to prove [spec 002](spec.md) works. Design: [plan.md](plan.md),
[data model](data-model.md), [FFI contract](contracts/ffi-feeds.md), and the
[UI contract](contracts/feeds-ui.md). Real-device steps are deferred until the Apple
Developer enrollment (#263); everything here runs on the Simulator or an ad-hoc signed Mac.

## 1. Automated checks (Rust)

From the repository root:

```sh
cargo test -p kento-core feed_schedule          # due rules, backoff, Retry-After, D1 selection
cargo test -p kento-feed discover               # discovery: 0, 1, several, relative, <base>
cargo test -p kento-storage feed_tests          # V18, apply, dedupe, link collision, D2, resubscribe
cargo test -p kento-storage backup              # backup round trip, pre-V18 backups
cargo test -p kento-storage --features fault-injection --test feed_apply_faults   # atomic apply
cargo test -p kento-uniffi --all-features --test feeds   # the FFI contract against the fixture server
cargo test --all-features                       # everything CI runs
cargo clippy --all-features --all-targets -- -D warnings
cargo fmt --all --check
```

Expected: all pass. `--test feeds` runs in a few seconds; its time limits are shortened
through the test `FetchPolicy`, which the `test-support` feature exposes. The test target
requires that feature, so it needs `--all-features` (or `--features test-support`).

## 2. Swift package and app builds

```sh
./scripts/build-ios.sh
(cd apps/ios/KentoKit && swift test)
(cd apps/ios && xcodegen generate)
```

Then build both destinations as CI does (`.github/workflows/ci.yml`, *Build & test*).
Expected: both builds succeed, and the iOS build's Info.plist contains
`BGTaskSchedulerPermittedIdentifiers` = `com.kafkade.kento.feed-refresh`:

```sh
plutil -p <DerivedData>/Build/Products/Debug-iphonesimulator/Kento.app/Info.plist | grep -A2 BGTask
```

## 3. UI checks (local only)

```sh
./scripts/ui-checks.sh FeedsUITests             # iPhone, on the "kento restore checks" Simulator
```

For the Mac, build with the ad-hoc entitlements and run `-only-testing:KentoUITests/FeedsMacUITests`
(see `apps/ios/README.md`). Leave the keyboard and mouse alone while it runs.

## 4. By hand (Simulator and Mac), against real feeds

Use a fresh library: delete the app from the Simulator first, or use a new Simulator.

| # | Step | Expected |
| --- | --- | --- |
| 1 | Subscribe with a feed address, for example `https://blog.rust-lang.org/feed.xml`. | The feed is in the list; at most 20 items are in the inbox, labelled with its title, within 10 s (SC-001). |
| 2 | Subscribe with a site address, for example `https://www.theverge.com`. | The feed list is offered or subscribed per the page; choosing one subscribes (story 3). |
| 3 | Subscribe again with step 1's address. | "You already follow …"; no new items. |
| 4 | Pull to refresh twice. | No duplicates; a second pull adds nothing. |
| 5 | Turn on airplane mode (Simulator: turn off the Mac's network), then relaunch, return to the foreground, and pull to refresh. | No alert or dialog (SC-005); the list says it's offline; items still open. |
| 6 | Subscribe to `http://localhost:9/feed.xml`, come back online, and pull to refresh a few times. | The feed shows "Failing", with "Couldn't connect to localhost." and a later next try (backoff). |
| 7 | Tag one item from step 1's feed, read another, then unsubscribe. | The confirmation explains what stays. The tagged and read items remain, with the source label; untouched inbox items from the feed are gone. |
| 8 | On the Mac, press ⌘R. | Feeds refresh; the status line updates. |
| 9 | Start a pull to refresh on a library with many feeds, and immediately scroll, open items, and search. | Everything responds at once (SC-003). |
| 10 | Start a restore (spec 001) while a refresh runs. | The restore proceeds; after it, no items from before the restore appear. |

## 5. Scale check (N-06, SC-003)

```sh
cargo test -p kento-uniffi --all-features --test feeds -- --ignored scale_500_feeds --nocapture
```

This runs an ignored test with 500 fixture feeds. Each is subscribed with one entry, then
refreshed with 20 entries, served after a 20 ms delay. It asserts that `inbox()` and
`search()` calls made during the refresh each return in under 100 ms, and that every entry is
added once; `--nocapture` prints the timings.
