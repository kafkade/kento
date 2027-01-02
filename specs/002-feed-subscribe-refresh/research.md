# Research: Subscribe to feeds and refresh them on iPhone and Mac

Phase 0 for [plan.md](plan.md). Each entry: the decision, why, and what else was considered.
Facts about today's code are in the spec's
[Current behavior and evidence](spec.md#current-behavior-and-evidence-mandatory).

## R1: Where the code lives

- **Decision**:
  - `kento-core` (zero I/O) gets the pure rules: when a feed is due for each kind of refresh,
    the backoff schedule, and which entries a first fetch keeps (D1).
  - `kento-feed` gets feed discovery from HTML bytes.
  - `kento-storage` gets one transactional "apply a fetch result" operation, unsubscribe
    (D2), and the migration.
  - `kento-uniffi` gets HTTP and the orchestration in a new `feeds` module: the fetch policy,
    the worker pool, cancellation, and the FFI records.
  - Swift gets the screens, the refresh triggers, network reachability, and the iPhone
    background task.
- **Rationale**: ADR-034 D-05 puts HTTP in `kento-uniffi`; AGENTS.md keeps `kento-core` free of
  I/O and domain rules in Rust (N-03). Keeping the rules in the core and storage crates lets
  the developer CLI reuse them later without copying.
- **Alternatives considered**: A new `kento-net` crate shared by the CLI and the facade:
  cleaner reuse, but a new crate for one client isn't needed while the CLI is a developer tool;
  revisit if the CLI adopts this code. Fetching in Swift with `URLSession`: rejected by D-05.

## R2: HTTP client

- **Decision**: `reqwest` 0.12 blocking with `rustls-tls`, already a workspace dependency and
  already in the app through `kento-sync`'s `http` feature. `kento-uniffi` depends on it
  directly, with no new features. One `Client` per `Library`, built lazily.
- **Rationale**: It's already compiled into the app and licence-checked (`deny.toml`); UniFFI
  calls are synchronous by design (ADR-019), and the app calls them off the main actor.
- **Alternatives considered**: async `reqwest` with a Tokio runtime and UniFFI async: a larger
  change to the FFI's threading model for no gain at 500 feeds. `ureq`: a new dependency.

## R3: Fetch policy (FR-019, FR-020)

- **Decision**:
  - **Time limits:** 10 s to connect, and 30 s for a whole request, including its body.
  - **Body size:** at most 10 MiB for a feed and 5 MiB for a page used for discovery. The
    body is read through a counting reader, and a larger body fails that feed as "too large".
  - **Redirects:** at most 5, through a custom `redirect::Policy` that also records whether
    every hop was permanent (301/308) and refuses targets that aren't `http` or `https`.
  - **Addresses:** only `http` and `https`. An address typed without a scheme gets `https://`.
  - **What a request sends:**
    - no cookie store;
    - `User-Agent: kento/<version> (+https://github.com/kafkade/kento)`;
    - `Accept` listing the feed types first, then HTML;
    - no `Accept-Encoding`: the workspace's `reqwest` has no `gzip` feature, and enabling one
      is left for later;
    - no `Referer`.
  - **Concurrency:** 6 requests at once overall, and at most 2 to the same host.
- **Rationale**: Bounded requests protect the device and the battery. Two per host is polite
  to blog hosts that serve many feeds. The limits are large enough for real feeds: the largest
  common feeds are about 1–3 MiB.
- **Alternatives considered**: No body limit, as the CLI does today: a hostile or broken server
  could exhaust memory. Refusing private-network addresses: it would break feeds on the
  reader's own network, and the spec allows them.

## R4: Telling "offline" from "this feed is failing" (FR-014)

- **Decision**:
  - Errors are classified per request: `Offline` (a DNS failure, or a connection that was
    refused or couldn't be made), `TimedOut`, `Http(status)`, `TooLarge`, `NotAFeed`,
    `TooManyRedirects`, `BadAddress`.
  - A run in which **every** attempted fetch ended in `Offline` is an offline run. Kento then
    changes no feed's health, and the report says `offline: true`.
  - In a mixed run, only the failures other than `Offline` count against a feed. An
    `Offline` result for one feed, when others succeeded, counts as a failure ("can't
    connect").
  - Before automatic refreshes, Swift checks `NWPathMonitor`. When there's no usable path,
    launch, foreground and background refreshes don't start; pull to refresh still runs and
    reports that the device is offline.
- **Rationale**: The OS's reachability answer alone misses captive portals and dead DNS. The
  run-level rule needs no extra state and never penalises feeds for the device being offline.
- **Alternatives considered**: Probing a well-known host: that adds network traffic the N-10
  statement doesn't list. Never counting connection errors: a dead host would never show as
  failing.

## R5: Due rules and backoff (FR-008, FR-009, FR-012, D3)

- **Decision**: A pure function in `kento-core` decides `is_due(feed, trigger, now)`, where
  `trigger` is `Automatic` (launch, foreground, background), `AllFeeds` (pull to refresh or
  the Mac's refresh command), or `OneFeed(id)`.
  - `OneFeed` is always due.
  - `AllFeeds` is due unless the feed is backing off (`now < next_attempt_at`).
  - `Automatic` also needs the last attempt to be at least 15 minutes old.
  - After the *n*-th failure in a row, `next_attempt_at = attempt + min(15 min × 2^(n−1),
    24 h)`.
  - A `Retry-After` from a 429 or 503 response, whether in seconds or as an HTTP date,
    overrides that when it is later, capped at 7 days.
  - A success clears `next_attempt_at`.
- **Rationale**: This is D3 as accepted. Storing `next_attempt_at` makes a server's
  `Retry-After` exact, and makes "due" one indexed comparison at 500 feeds.
- **Alternatives considered**: Deriving backoff from `error_count` and `last_fetched_at` with
  no new column: it can't represent `Retry-After`.

## R6: First fetch keeps the newest 20 (D1), without re-adding the rest later

- **Decision**:
  - On a feed's first successful fetch after subscribing, entries are ordered newest first by
    publication date. Undated entries keep their order in the document and go after the
    dated ones.
  - The first 20 become inbox items. The key of each remaining entry (its GUID, or its
    canonical link when it has no GUID) goes into a new table, `feed_skipped_entries`, so a
    later refresh treats it as already seen.
  - Later fetches add every entry not yet seen.
- **Rationale**: Without a record of the skipped entries, the next refresh would add them,
  which defeats D1. A date cutoff fails for undated feeds.
- **Alternatives considered**:
  - A date watermark per feed: simpler, but wrong for undated entries.
  - Creating the skipped entries as archived items: that puts hundreds of unwanted items in
    search and the backup.

## R7: Duplicate entries and links already in the library (FR-011)

- **Decision**:
  - Entry links are canonicalised with `kento_extract::canonicalize_url`, the same function
    the share extension's ingest uses (`crates/kento-uniffi/src/lib.rs:1806`).
  - Within a feed, an entry is already seen when its GUID matches the feed's item metadata or
    skipped entries. An entry without a GUID is matched by its canonical link.
  - An entry whose canonical link already belongs to another item (a saved page, or another
    feed's item) is skipped silently. It creates nothing, and the feed's refresh doesn't fail.
    This resolves the unique-index conflict the CLI hits
    (`crates/kento-storage/migrations/V4__url_unique_index.sql`).
- **Rationale**: One item per link matches R-05's rule of deduplicating by canonical URL.
  Applying the same canonicalisation to every source keeps that rule consistent.
- **Alternatives considered**: Linking the existing item to a second feed: the model has one
  feed per item (`feed_item_meta` is keyed by item); not needed for the alpha.

## R8: Unsubscribe keeps a feed's kept items and their label (D2)

- **Decision**:
  - Unsubscribing is a soft delete. A new column, `feeds.unsubscribed_at`, is set, and the
    feed's row, title, and item metadata stay, so kept items keep their source label.
  - In the same transaction, the feed's **untouched** items are deleted. An item is untouched
    when all of these hold:
    - its status is `inbox` and `read_at` is null;
    - no highlight has it as its source (`highlight_meta.source_item_id`);
    - it has no notes;
    - it has no tags;
    - it isn't in any collection.
  - Feed lists, refresh, OPML export, and the duplicate check ignore unsubscribed feeds.
  - Subscribing again to the same address revives the row: `unsubscribed_at` is cleared, the
    validators are reset so the next fetch is a full one, and `is_first_fetch` semantics
    apply again (D1).
- **Rationale**: The source label comes from the join to `feeds`
  (`crates/kento-uniffi/src/lib.rs:648`). A hard delete cascades the metadata away
  (`V1__initial_schema.sql:52-58`). A soft delete keeps the label without rebuilding tables
  (SQLite can't change a foreign key's `ON DELETE` without copying the table). It also keeps
  the one row per address that `feeds.url UNIQUE` requires.
- **Alternatives considered**:
  - A `source_name` column copied onto items: it duplicates data, and a renamed feed would
    drift from it.
  - Rebuilding `feed_item_meta` with `feed_id` nullable: a table copy in a migration, for the
    same result.

## R9: Feed discovery (FR-002)

- **Decision**:
  - A new `kento_feed::discover(html: &[u8], base_url: &str) -> Vec<FeedCandidate>` reads the
    `<link>` elements whose `rel` includes `alternate` and whose `type` is
    `application/rss+xml`, `application/atom+xml`, `application/feed+json`,
    `application/json`, or `application/xml`.
  - Each `href` is resolved against `<base href>` if the page has one, otherwise against the
    page's final URL. Only `http` and `https` results are kept, duplicates are removed, and
    document order is kept. A candidate's title is the link's `title` attribute, if any.
  - `scraper` (already in the app through `kento-extract`) becomes a dependency of
    `kento-feed`.
  - The facade fetches the address. If the body parses as a feed, the reader is subscribed to
    it. Otherwise it runs `discover` on the body:
    - no candidates: "no feed found";
    - one candidate: subscribe to it;
    - several: return them for the reader to choose.
- **Rationale**: This is exactly "the feeds the page advertises" (spec story 3). The crate
  already claims discovery (`crates/kento-feed/src/lib.rs:3-8`), so this makes that true.
- **Alternatives considered**: Guessing common paths (`/feed`, `/rss.xml`): extra requests
  to a site the reader didn't ask about, and the spec scopes discovery to what the page
  advertises.

## R10: Network work never holds the database (FR-016, N-08)

- **Decision**: A refresh runs in three phases.
  1. **Plan** (database lock held briefly): read the active feeds and choose the due ones.
  2. **Fetch** (no lock): a worker pool does the HTTP requests and parses the bytes.
  3. **Apply** (the lock held once per feed): one transaction per feed writes its new items,
     skipped entries, validators, health, and `next_attempt_at`.

  The plan phase also records the library's generation, a counter that restore commit and
  undo increment (ADR-035). Apply is skipped when the generation has changed or the feed no
  longer exists, so a restore during a fetch never mixes old results into the new library.

  Only one refresh runs at a time: a second call returns at once with
  `already_running: true`.
- **Rationale**: Every other `Library` call takes the same `Mutex<Database>`
  (`crates/kento-uniffi/src/lib.rs:1212`). Holding it only for short transactions keeps
  reading, triage, and search under 100 ms (N-06).
- **Alternatives considered**: A second database connection for refresh: WAL mode allows it,
  but the app's one-owner rule for the handle (N-08, ADR-035) would need revisiting. Not
  needed when the lock is held this briefly.

## R11: Cancellation (FR-017, N-08)

- **Decision**:
  - `Library.cancel_feed_refresh()` sets a flag. Workers check it before starting each
    request, and the apply phase checks it before each feed.
  - A request already in flight finishes, or hits its time limit, and its result is still
    applied if the flag was set after it completed. Nothing is half-written, because each feed
    is applied in one transaction.
  - Swift calls cancel when the scene leaves the foreground, when a restore starts, and when
    the background task's time runs out.
  - If the system ends the app mid-transaction, SQLite rolls back on the next open.
- **Rationale**: This is the definition N-08 asks for. Blocking `reqwest` can't abort a
  request in flight, but the 30-second limit bounds the wait, and the OS suspending the
  process is safe.
- **Alternatives considered**: Async requests with `abort`: see R2.

## R12: iPhone background refresh (D4)

- **Decision**:
  - The iPhone app uses SwiftUI's `.backgroundTask(.appRefresh("com.kafkade.kento.feed-refresh"))`
    on the `WindowGroup`, in an iOS-only scene extension in `Kento/iOS`. The Mac gets a no-op
    version in `Kento/macOS`, so `Kento/Shared` stays platform-neutral (R-13).
  - Each time the app goes to the background, it submits a `BGAppRefreshTaskRequest` with
    `earliestBeginDate` one hour later.
  - The task runs an `Automatic` refresh. Task cancellation calls `cancel_feed_refresh()`.
  - The identifier goes in `BGTaskSchedulerPermittedIdentifiers`, and `fetch` in
    `UIBackgroundModes`. They live in a committed partial `Kento/iOS/Info-iOS.plist`, wired
    through `project.yml` for the iOS SDKs only; Xcode merges it with the generated plist.
  - The identifier uses the kento name, so #248b's bundle-ID change doesn't touch it.
  - The existing relay-sync `background_refresh` isn't scheduled by the app today, and isn't
    touched.
- **Rationale**: This is D4 as accepted, best effort only. The SwiftUI API handles
  registration and expiration through task cancellation.
- **Alternatives considered**: `BGTaskScheduler.register` in an app delegate: more code for
  the same effect.
- **To confirm during implementation**: that XcodeGen and Xcode 27 merge a partial
  `INFOPLIST_FILE` with `GENERATE_INFOPLIST_FILE = YES` for one SDK only. If they don't, fall
  back to a full iOS plist for the target.

## R13: Testing HTTP without new dependencies

- **Decision**: A small fixture HTTP/1.1 server for tests, in
  `crates/kento-uniffi/tests/support/fixture_server.rs`. It is built on `std::net::TcpListener`
  and a thread, and serves scripted responses: status, headers, body, delays, redirects, and a
  request log for asserting `If-None-Match` and `If-Modified-Since`. Time limits and body
  limits are injected through a crate-private `FetchPolicy` so tests run fast (for example, a
  200 ms time limit). "Offline" is simulated with an address on a port that refuses
  connections.
- **Rationale**: No new dependency to licence-check. The fixtures cover every edge case in
  the spec deterministically.
- **Alternatives considered**: `wiremock` or `httpmock`: convenient, but they bring Tokio and
  more licences into dev-dependencies for a few dozen scripted responses.

## R14: FFI shape and errors

- **Decision**:
  - New records and enums in `kento-uniffi`: `FeedSubscription`, `FeedFolderView`,
    `FeedCandidate`, `SubscribeOutcome`, `RefreshTrigger`, `FeedRefreshReport`, and
    `FeedFailure`.
  - A new error type, `SubscribeError`, for the subscribe call's outcomes the UI must tell
    apart. `KentoError` stays unchanged for everything else.
  - Times are Unix epoch milliseconds, like `ContentItem`.
  - The exact shapes are in [contracts/ffi-feeds.md](contracts/ffi-feeds.md).
- **Rationale**: ADR-019 keeps `KentoError` coarse and stable. Subscribe needs distinct cases:
  already subscribed with a link to the feed, offline, not a feed, no feed found.
- **Alternatives considered**: New `KentoError` variants: that widens every call's error type
  for one call's needs.
