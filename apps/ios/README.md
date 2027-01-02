# kento Apple app (iPhone and Mac) + KentoKit

The Rust `kento-core` library is consumed on Apple platforms through
**KentoKit** — an idiomatic Swift wrapper over the UniFFI-generated bindings,
packaged with the Rust core as an `XCFramework`. The conventions are fixed by
[ADR-019](../../docs/adr/019-uniffi-boundary-and-error-mapping.md); the reference
implementation (flat `KentoError`, the stateful `Library` handle, and the
Swift package) landed with issue #113.

`apps/ios/Kento` is the production SwiftUI app, one target for iPhone and Mac
(N-04) over content served entirely by the Rust core via the `Library` handle.
Each platform has its own layout and capabilities over shared code:

- `Kento/Shared`: the app entry point, library bootstrap and environment, the
  reader, review, the backup and restore flows (`SettingsForm`), and the shared
  components. Small platform-only modifiers live in
  `Presentation/PlatformModifiers.swift`.
- `Kento/iOS`: the iPhone tab shell (**Inbox**, **Saved**, **Search**,
  **Review**) and Settings as a sheet.
- `Kento/macOS`: the Mac sidebar shell (**Inbox**, **Later**, **Archive**,
  **All Items**, **Review**) with the list beside the reader, toolbar search, and
  Settings as a window (⌘,). This is a first, plain layout; the Mac design and
  keyboard shortcuts come with #254 (R-13). It consumes the XCFramework through the
KentoKit package with **no hand-written FFI glue**. The library is the
on-device SQLite store (#118 /
[ADR-020](../../docs/adr/020-mobile-storage-ownership-and-cache-policy.md)). A
fresh install starts empty; the demo corpus (`Library()`) is only for SwiftUI
previews and tests. If the library can't be opened, the app shows
`LibraryUnavailableView` with recovery steps instead of the tabs, and share
captures wait in the staging folder until it opens (R-01, R-02, ADR-034 D-12).

`apps/ios/ShareExtension` is the **share-sheet capture extension**: it accepts a
URL and/or selected text from any app's share sheet and stages it for the main
app to ingest, per
[ADR-021](../../docs/adr/021-share-extension-ingestion-contract.md). The
extension does **no** networking, extraction, or database access — it writes one
atomic JSON drop file per capture into the shared App Group and dismisses
immediately, so sharing stays fast and works offline. The main app finalizes
staged captures on its next launch/foreground.

## App architecture

- **`AppEnvironment`** is the composition root / DI container. It is created once
  at launch, holds the single `Library` handle, and is injected into the view
  tree with `.environmentObject`. Every screen reads `library` from it rather
  than constructing its own.
- **`StorageLocation`** resolves *where* the on-device store lives per ADR-020:
  a shared **App Group** container (`group.dev.pergamon`) with
  `kento.db` + a backup-excluded `blobs/` tree, the backup-excluded
  `previous/` and `restore-staging/` working directories for safe restore and
  undo (ADR-035), plus the `staging/inbox/` drop folder the share extension
  writes to (ADR-021). It runs
  on launch and is the seam the SQLite-backed `Library` (#118) slots into. If the
  App Group is not provisioned (e.g. a bare Simulator with no signing team) it
  falls back to the app container, so the app always launches.
- **Backup and restore** (`Settings`, `RestoreFlow.swift`): back up to Files
  (optionally passphrase-protected), restore after a preview and confirmation,
  undo the last restore once, and export OPML or JSON. A restore is checked into
  a staged copy first and replaces the library in one transaction, so a bad or
  interrupted restore never empties it (spec 001, ADR-035).
- **`RootView`** is the `TabView` shell; each tab owns its own
  `NavigationStack`. `DetailView` is the shared **reader**: it re-fetches by id
  via `library.item(id:)` (exercising the throwing FFI path) and renders the
  normalized extracted content (`contentText`) as a readable article. Because
  the content is served entirely from the local core, the reader works offline.
- **Inbox triage** (`InboxView`) filters by status, feed/source
  (`library.sources()`), and read/unread state, and exposes per-item swipe
  actions — mark read/unread, save for later, archive — that call the `Library`
  triage mutations and refresh in place. The reader offers the same actions from
  its toolbar. Mutations persist in the on-device library across launches.
- **Search** (`SearchView`) runs `library.searchFiltered(query:facets:)` with
  faceted filters — content type, status, tag, source, and a published-within
  date preset — mirroring the CLI/web facet set. Active facets show as removable
  chips.
- **Feeds** (spec 002; `Kento/Shared/Features/Feeds`): subscribe by a feed's
  or a website's address (`SubscribeForm`, with `CandidatePicker` when a page
  lists several feeds), the feed list grouped by folder with each feed's
  health in words (`FeedListView`, `FeedRow`), and a feed's items
  (`FeedItemsView`). On iPhone, the Inbox's **Feeds** button opens the list,
  and a line under the Inbox title appears while a feed is failing; on Mac,
  feeds have a section in the sidebar, with **Refresh Feeds** (⌘R) and
  **Subscribe** in the toolbar. `FeedRefresher`, owned by `AppEnvironment`,
  keeps one refresh in flight off the main actor: on launch and return to the
  foreground (only with a network path, through `NWPathMonitor`), on pull to
  refresh and ⌘R, and, on iPhone, in the background
  (`com.kafkade.kento.feed-refresh`, best effort, in `Kento/iOS/Info-iOS.plist`
  and `Kento/iOS/App/BackgroundRefresh.swift`). It never starts while a
  restore runs, and shows outcomes in a status line, never a dialog. The
  fetching itself happens in the Rust core (ADR-037).
- **Bookmarks & organization** (`SavedView`) folds collection and tag browsing
  into the Saved tab via a scope picker (All / Status / Collections / Tags),
  including a nested collection tree with per-collection counts. The reader's
  **Organize** sheet (`OrganizeSheet`) assigns and removes tags and collection
  memberships — assigning existing entries or creating new ones inline — through
  the `Library` organization mutations.

## Share extension (capture)

`ShareExtension` implements ADR-021's **stage-then-finalize** split so the share
sheet is fast and offline-safe, and all ingestion logic lives in one place (the
Rust core), never duplicated in the extension.

- **`ShareCaptureSaver`** (`ShareExtension/Shared`) does the work on both
  platforms; **`ShareViewController`** (`ShareExtension/iOS`, UIKit, and
  `ShareExtension/macOS`, AppKit) shows the status. Together they read the shared
  `NSItemProvider`s — a URL, plain text, or both — classifies the capture
  (`url`, `url_with_selection`, or `text`), and writes a single `StagedCapture`
  to the App Group drop folder, then completes immediately. It never touches the
  network or the database.
- **`Shared/`** holds the code compiled into *both* the app and the extension:
  `AppGroup` (the group id + on-disk layout), `StagedCapture` (the on-disk JSON
  contract, independent of the UniFFI `ShareCapture`), and `StagingInbox` (the
  filesystem contract — atomic `.json.tmp`→rename writes, oldest-first draining,
  post-commit deletes).
- **`StagingFinalizer`** is the app-side drainer. It reads pending captures
  oldest-first, maps each `StagedCapture` onto the core's `ShareCapture` FFI
  record, calls `Library.ingestShareCapture` (canonicalize → dedupe →
  create/enrich bookmark → attach highlight), and deletes the file **only after**
  the write commits. A crash between commit and delete simply reprocesses the
  survivor; the core's dedupe (canonical URL, or `capture_id` for text) makes
  that converge rather than duplicate. `AppEnvironment.finalizePendingCaptures()`
  runs it on launch (`.task`) and on every foreground (`scenePhase == .active`),
  then posts library/review change notifications so open surfaces reload.

Captured URLs land as **bookmarks in the inbox**; deferred fetch + readability
extraction (upgrading a bookmark to a full article) is intentionally out of scope
for #119 and happens later behind the same `Library` surface.

## Layout

| Path | Committed? | What |
|------|-----------|------|
| `KentoKit/Package.swift` | yes | SwiftPM package: wrapper + binary/bindings targets + tests |
| `KentoKit/Sources/KentoKit/*.swift` | yes | idiomatic wrapper (re-exports, `Identifiable`, `Date`, labels) |
| `KentoKit/Tests/KentoKitTests/*.swift` | yes | XCTest suite (`swift test`) |
| `Kento/Shared/App/*.swift` | yes | app entry point, library bootstrap, DI container, ADR-020 storage seam, ADR-021 finalizer |
| `Kento/Shared/Root/*.swift` | yes | the screen shown when the library can't open |
| `Kento/Shared/Features/**/*.swift` | yes | reader, highlights, organize, review, search facets, backup and restore |
| `Kento/Shared/Components/*.swift` | yes | shared list row, triage actions, wrapping chip layout |
| `Kento/Shared/Presentation/*.swift` | yes | SwiftUI styling (SF Symbols, tints), platform-only modifiers |
| `Kento/iOS/**/*.swift` | yes | iPhone: tab shell, Inbox, feed list screen, Saved, Search, Settings sheet, background refresh |
| `Kento/iOS/Info-iOS.plist` | yes | iPhone-only Info.plist keys (background feed refresh), merged into the generated one |
| `Kento/macOS/**/*.swift` | yes | Mac: sidebar shell with feeds, list and reader, Settings window, Refresh Feeds command |
| `Kento/Kento-iOS.entitlements` | yes | App Group `group.dev.pergamon` |
| `Kento/Kento-macOS.entitlements` | yes | Mac sandbox, user-selected files, network, App Group (signed builds) |
| `Kento/Kento-macOS-AdHoc.entitlements` | yes | the same without the App Group, for local unsigned Mac builds |
| `Shared/*.swift` | yes | app+extension shared code: App Group, staging contract, inbox |
| `ShareExtension/Shared/*.swift` | yes | share capture → staged JSON (both platforms) |
| `ShareExtension/iOS/*.swift`, `ShareExtension/macOS/*.swift` | yes | each platform's status view |
| `ShareExtension/Info.plist` | yes | `NSExtension` share activation rules |
| `ShareExtension/ShareExtension-*.entitlements` | yes | iPhone: App Group; Mac: sandbox and App Group, or sandbox only (ad-hoc) |
| `KentoUITests/iOS/*.swift` | yes | UI checks on the iPhone Simulator (`scripts/ui-checks.sh`) |
| `KentoUITests/macOS/*.swift` | yes | smoke and feed checks of the Mac app |
| `KentoUITests/Support/*.swift` | yes | a local feed server for the feed checks, over the Rust tests' feed fixtures |
| `KentoUITests/KentoUITests-macOS.entitlements` | yes | lets the Mac test runner's feed server listen on localhost |
| `HostSmoke/main.swift` | yes | host-side smoke test (`scripts/smoke-macos.sh`) |
| `project.yml` | yes | xcodegen spec for the app target |
| `KentoKit/Sources/KentoBindings/*.swift` | no (generated) | UniFFI Swift bindings |
| `KentoKit/Frameworks/KentoFFI.xcframework` | no (generated) | Rust static-lib XCFramework (iOS device + simulator + macOS) |
| `Kento.xcodeproj` | no (generated) | produced by `xcodegen` |

The generated artifacts are git-ignored and rebuilt on demand by
`scripts/build-ios.sh`.

## Prerequisites

- Xcode (with iOS SDK + simulators)
- Rust toolchain (`rustup`)
- [`xcodegen`](https://github.com/yonaskolb/XcodeGen): `brew install xcodegen`

## Build the XCFramework + bindings

Everything downstream depends on this step, which builds the Rust core for iOS
device, iOS simulator, and the macOS host, generates the Swift bindings, and
assembles `KentoKit/Frameworks/KentoFFI.xcframework`:

```sh
./scripts/build-ios.sh
```

## Run the Swift unit tests (fast, no Simulator)

KentoKit's tests run natively on the macOS host via the XCFramework's macOS
slice:

```sh
cd apps/ios/KentoKit && swift test
```

## Run the UI checks (iPhone Simulator)

`KentoUITests` drives the app on the Simulator: an empty library on a fresh
install, a failed open and the captures that wait for it (#247), the backup,
restore, undo, and export flows of spec 001 (quickstart §4), and feeds
(`FeedsUITests`, spec 002: subscribe, choose among a site's feeds, the offline
message, a failing feed's reason, unsubscribe). The feed checks serve their
feeds from `FixtureFeedServer` (`KentoUITests/Support`), a small server the
test starts on localhost, and type its `http://localhost:<port>/…` addresses
into the subscribe form. From the repo root, after `./scripts/build-ios.sh`:

```sh
./scripts/ui-checks.sh                         # every check
./scripts/ui-checks.sh BackupRestoreUITests    # one class (or Class/testName)
./scripts/ui-checks.sh FeedsUITests            # the feed checks
```

The script writes the backup files the checks restore
(`crates/kento-uniffi/tests/ui_fixtures.rs`) into the Simulator's Files app,
then runs `xcodebuild test`. It uses a simulator named "kento restore checks"
(or `KENTO_SIMULATOR`). Keep it for kento alone: UI tests from another project
running at the same time can interrupt these. Leave the keyboard and mouse
alone while it runs. CI doesn't run these checks.

Debug builds accept launch arguments the checks use: `-KentoUITestReset YES`
deletes the library first, `-KentoForceOpenFailure YES` makes the open fail,
`-KentoStageCapture <url>` stages a capture as the share extension would, and
`-KentoForceNoRoomForUndo YES` makes a restore skip undo. Release builds have
none of them.

## Build & run the app

From the repo root, after `./scripts/build-ios.sh`:

```sh
# 1. Generate the Xcode project.
cd apps/ios && xcodegen generate

# 2. Build for a simulator on an iOS 26 runtime (the app's minimum); list them
#    with `xcrun simctl list devices available`.
xcodebuild -project Kento.xcodeproj -scheme Kento \
  -destination 'platform=iOS Simulator,name=iPhone 17' build

# 3. (optional) install + launch in a booted simulator.
xcrun simctl boot 'iPhone 17' || true
APP=$(find ~/Library/Developer/Xcode/DerivedData -name Kento.app \
  -path '*Debug-iphonesimulator*' | head -1)
xcrun simctl install booted "$APP"
xcrun simctl launch booted dev.pergamon.app
```

The app's App Group entitlement is applied ad-hoc on the Simulator, so no
signing team is required for simulator builds. **Device** builds need a signing
team with `group.dev.pergamon` registered on the provisioning profile.

## Build & run on Mac

The same scheme builds the native Mac app (not Catalyst). Until signing lands
(#248), build it ad hoc with the entitlements that leave out the App Group; the
library then lives in the app's own sandbox container, and the share extension
reports "Sharing unavailable":

```sh
cd apps/ios && xcodegen generate
xcodebuild -project Kento.xcodeproj -scheme Kento -destination 'platform=macOS' \
  KENTO_MACOS_ENTITLEMENTS=Kento/Kento-macOS-AdHoc.entitlements \
  KENTO_MACOS_SHARE_ENTITLEMENTS=ShareExtension/ShareExtension-macOS-AdHoc.entitlements \
  CODE_SIGN_IDENTITY=- CODE_SIGN_STYLE=Manual DEVELOPMENT_TEAM= build
```

CI builds the app this way, and for the iOS Simulator, on pull requests that
touch the app or a crate it links (`docs/ci-jobs.md`).

Add `test -only-testing:KentoUITests` (instead of `build`) for the Mac checks:
`MacSmokeUITests` and `FeedsMacUITests` (subscribe, ⌘R, unsubscribe; spec
002). Leave the keyboard and mouse alone while they run, and don't run them
alongside another project's Mac UI tests.

If a Mac build was quit by killing it, macOS may reopen it with no window, from
the saved window state. Launch it with `-ApplePersistenceIgnoreState YES` (the
Mac UI tests always do).

## Fast inner loop (no Xcode, no package)

To validate the raw binding contract directly against the generated bindings:

```sh
./scripts/smoke-macos.sh
```

This links the macOS build of the facade and runs `HostSmoke/main.swift` against
the generated bindings, exercising the `Library` handle and the throwing
`item(id:)` error path.
