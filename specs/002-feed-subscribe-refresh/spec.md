# Feature Specification: Subscribe to feeds and refresh them on iPhone and Mac

**Feature Branch**: `002-feed-subscribe-refresh`

**Created**: 2027-01-01

**Status**: Accepted (2027-01-01, with D1–D4 as recommended)

**Input**: User description: "#250" (feat(ios): subscribe to feeds and refresh on device, R-03, R-04)

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Subscribe to a feed and see its items (Priority: P1)

The reader pastes or types a feed address into kento on iPhone or Mac. kento checks it, shows
the feed's name, and subscribes. The feed's current items appear in the inbox, labelled with the
feed's name, ready to triage and read offline.

**Why this priority**: Feeds are half of the reading loop (J2), and nothing in the app can bring
them in today. Without this, the M1 dogfood can't start.

**Independent Test**: On a fresh library, subscribe to a fixture feed (RSS, Atom, and JSON Feed
each) by its feed address; its items appear in the inbox with the feed's name as their source,
and stay after a relaunch in airplane mode.

**Acceptance Scenarios**:

1. **Given** a library, **When** the reader subscribes with an RSS, Atom, or JSON Feed address,
   **Then** the subscription appears in the feed list with the feed's title, and the feed's
   items appear in the inbox with that title as their source.
2. **Given** a subscription to a feed, **When** the reader subscribes to the same feed again
   (the same address, or an address that redirects to it), **Then** kento refuses and says the
   reader is already subscribed, and no items are duplicated.
3. **Given** an address that doesn't answer, answers with an error, or isn't a feed, **When**
   the reader subscribes, **Then** kento says why in plain words, nothing is added, and the
   reader can correct the address.
4. **Given** the device is offline, **When** the reader tries to subscribe, **Then** kento says
   it needs a connection, with no error dialog beyond that message.

---

### User Story 2 - New items arrive without asking (Priority: P1)

When the reader opens kento, comes back to it, or pulls down on the list, kento checks their
feeds and new items appear in the inbox. Feeds that haven't changed cost almost nothing, a feed
that keeps failing is tried less often, and being offline is quiet.

**Why this priority**: A subscription that never updates is worthless; refresh is what makes
kento a feed reader (R-04, ADR-034 D-07).

**Independent Test**: Subscribe to a local fixture server's feeds, add entries on the server,
then trigger each refresh path (launch, return to foreground, pull to refresh) and confirm the
new entries appear once, unchanged feeds are answered "not modified", and offline refresh shows
no error dialog.

**Acceptance Scenarios**:

1. **Given** subscriptions whose feeds have new entries, **When** the app launches, returns to
   the foreground, or the reader pulls to refresh, **Then** the new entries appear in the inbox
   exactly once.
2. **Given** a feed whose server supports conditional requests and hasn't changed, **When** it
   is refreshed, **Then** kento reuses what it has and downloads no feed body.
3. **Given** the device is offline, **When** any refresh runs, **Then** no error dialog or alert
   appears, existing items stay readable, and feed health doesn't count the offline attempt as
   the feed's failure.
4. **Given** a feed that has failed several times in a row, **When** automatic refreshes run,
   **Then** kento tries it less often (backoff), and a refresh the reader starts for that one
   feed still tries it right away.
5. **Given** a refresh is running, **When** the reader keeps reading, triaging, or searching,
   **Then** the app stays responsive, and a refresh interrupted by leaving the app keeps every
   feed it completed.

---

### User Story 3 - Subscribe from a website address (Priority: P2)

The reader doesn't know the feed's address, only the site's (for example a blog's home page).
kento finds the feeds the site advertises and subscribes to the one the reader picks.

**Why this priority**: Most readers know sites, not feed URLs (R-03 "add by site URL"); but a
reader who has the feed URL can already subscribe with story 1.

**Independent Test**: Against fixture pages that advertise zero, one, and several feeds,
subscribing with the page's address finds and offers exactly the advertised feeds.

**Acceptance Scenarios**:

1. **Given** a site address whose page advertises one feed, **When** the reader subscribes with
   it, **Then** kento subscribes to that feed.
2. **Given** a page advertising several feeds, **When** the reader subscribes with it, **Then**
   kento lists them by title and subscribes to the one the reader picks.
3. **Given** a page advertising no feed, **When** the reader subscribes with it, **Then** kento
   says it found no feed at that address.

---

### User Story 4 - See how each feed is doing, and unsubscribe (Priority: P2)

The reader opens the list of subscriptions, grouped by folder. Each feed shows when it last
updated and whether it is failing, with the reason. The reader can refresh one feed or
unsubscribe from it; unsubscribing never removes what they kept.

**Why this priority**: Per-feed health is part of R-04, and unsubscribe is part of R-03; both
matter once the reader has more than a handful of feeds.

**Independent Test**: With fixture feeds that succeed, fail with an HTTP error, time out, and
return invalid content, the list shows each one's state and last update; unsubscribing a feed
whose items were triaged, highlighted, or tagged keeps those items.

**Acceptance Scenarios**:

1. **Given** subscriptions in folders (for example from an OPML import), **When** the reader
   opens the feed list, **Then** feeds appear under their folders, and feeds without one appear
   at the top level.
2. **Given** a feed that is failing, **When** the reader looks at the list, **Then** it is
   marked as failing, not only by colour, and shows the last error in plain words and when it
   last updated successfully.
3. **Given** a feed, **When** the reader unsubscribes, **Then** the subscription is gone, no
   further items arrive from it, and items the reader kept stay in the library (see
   [D2](#d2-what-unsubscribing-keeps)).

### Edge Cases

- The feed address redirects (permanently or temporarily), or the redirect chain is too long
  or loops.
- The server answers very slowly, sends an enormous body, or never finishes.
- The address isn't `http` or `https`, or points at a local or private network address.
- The feed is valid but empty, or has entries with no link, no title, or no identifier.
- A feed entry's link is already in the library: saved from the share sheet, or published by
  another subscribed feed.
- A feed reuses an identifier for a different entry, or changes every entry's identifier.
- A feed has hundreds of entries the first time it is fetched.
- The server asks kento to slow down (too many requests, or service unavailable with a retry
  time).
- The app goes to the background, or the system ends it, in the middle of a refresh.
- 500 subscriptions refresh at once (N-06's scale) on a slow connection.
- A restore (spec 001) or an import runs while a refresh is in progress.
- The reader unsubscribes from a feed while it is being refreshed.

## Requirements *(mandatory)*

### Functional Requirements

**Subscribing (R-03)**

- **FR-001**: Readers MUST be able to subscribe on iPhone and on Mac by entering a feed address
  (RSS, Atom, or JSON Feed).
- **FR-002**: Readers MUST be able to subscribe by entering a website address; kento MUST find
  the feeds the page advertises, subscribe directly when there is one, let the reader choose
  when there are several, and say so when there are none.
- **FR-003**: kento MUST refuse a subscription to a feed the reader already follows, whether
  given the same address or one that redirects to it, and say that they already follow it.
- **FR-004**: A new subscription MUST bring in the feed's current entries as inbox items
  labelled with the feed's title (how many: [D1](#d1-what-a-new-subscription-brings-in)).
- **FR-005**: When subscribing fails, kento MUST say why in plain words (can't connect, the
  server answered with an error, not a feed, no feed found on the page) and add nothing.
- **FR-006**: Readers MUST be able to unsubscribe from a feed; no further items arrive from it,
  and items the reader kept stay in the library
  ([D2](#d2-what-unsubscribing-keeps)).
- **FR-007**: The feed list MUST show subscriptions grouped by their folders; folders created
  elsewhere (an OPML import, a restored backup) are kept and shown.

**Refreshing (R-04)**

- **FR-008**: kento MUST refresh subscriptions when the app launches, when it returns to the
  foreground, and when the reader pulls to refresh (or uses the Mac's refresh command), subject
  to [D3](#d3-how-often-automatic-refresh-re-checks-a-feed).
- **FR-009**: Readers MUST be able to refresh a single feed from the feed list, which tries it
  immediately even if it is in backoff.
- **FR-010**: Each refresh MUST use conditional requests (the validators the server gave last
  time) and treat "not modified" as a successful, empty refresh.
- **FR-011**: Each new entry MUST be added once: entries already seen from the same feed (by the
  feed's entry identifier, or by link when there is none) are skipped, and an entry whose link
  is already in the library doesn't create a second item or fail the refresh.
- **FR-012**: A feed that fails repeatedly MUST be retried less often by automatic refreshes
  (per-feed backoff), and kento MUST honour a server's request to slow down.
- **FR-013**: One failing feed MUST NOT stop the others from refreshing.
- **FR-014**: When the device is offline, refreshes MUST fail quietly: no error dialog or
  alert, and no change to any feed's health.
- **FR-015**: Each feed MUST keep its health: when it last updated successfully, whether it is
  failing, how many times in a row, and the last error in plain words. A successful refresh
  clears the failure.
- **FR-016**: A refresh MUST never keep the library busy while waiting for the network:
  reading, triage, search, backup, and restore stay available while feeds download (N-08).
- **FR-017**: If a refresh is cut short (the app leaves the foreground, the system ends it, a
  restore starts), every feed that finished keeps its new items, no feed is left half-added,
  and the next refresh picks up the rest (N-08).
- **FR-018**: On iPhone, kento MAY also refresh in the background when the system allows it;
  nothing MUST depend on it (ADR-034 D-07; scope: [D4](#d4-background-refresh-in-this-feature)).

**Network bounds (ADR-034 D-05, N-10)**

- **FR-019**: Every feed and page request MUST be bounded: a time limit, a maximum body size, and
  a maximum number of redirects; a request that exceeds one fails that feed with a clear reason.
- **FR-020**: kento MUST only fetch `http` and `https` addresses, and MUST send nothing that
  identifies the reader beyond what fetching requires (no cookies, accounts, or tracking
  identifiers).
- **FR-021**: The only network traffic this feature adds MUST be fetching subscribed feeds and
  discovering a feed from an address the reader entered, matching the data-ownership statement
  (N-10).

### Key Entities

- **Subscription (feed)**: a feed the reader follows: its address, title, site, optional folder,
  the server's validators from the last fetch, and its health (last successful update, failures
  in a row, last error, when it may next be tried automatically).
- **Feed folder**: a named, optionally nested group of subscriptions (from OPML or a backup).
- **Feed item**: an inbox item that came from a subscription; it remembers its feed and the
  feed's identifier for the entry, so the same entry is never added twice.
- **Refresh run**: one pass over some or all subscriptions, started by launch, foreground, pull to
  refresh, a single-feed refresh, or the system; it reports new items and failures per feed.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On a normal connection, subscribing by feed address shows the feed's items in the
  inbox within 10 seconds of confirming.
- **SC-002**: After new entries are published, they appear in the inbox within 10 seconds of the
  reader pulling to refresh, for a library with 50 subscriptions on a normal connection.
- **SC-003**: With 500 subscriptions refreshing, the inbox and search still respond in under 100
  ms (N-06).
- **SC-004**: Across repeated refreshes of unchanged feeds, no entry is ever added twice, and
  feeds that support conditional requests download no feed body.
- **SC-005**: With the device offline, a launch, a return to the foreground, and a pull to
  refresh show no error dialog or alert (0 across the three).
- **SC-006**: A reader can tell which feeds are failing, and why, from the feed list alone,
  without colour (N-07).
- **SC-007**: After a refresh is interrupted at any point, the next launch shows each entry at
  most once, and the library opens and works normally.

## Assumptions

- Feed items keep the text the feed provides; fetching and extracting the full article is R-05
  (#251, its own spec).
- Both `http` and `https` feeds are allowed: many feeds are still plain `http`. Fetching happens
  in the Rust facade (ADR-034 D-05), so Apple's App Transport Security doesn't apply to it.
- Addresses that resolve to local or private networks are allowed (the reader may run a feed on
  their home network), limited by FR-019 and FR-020.
- Bulk subscribing from an OPML file is the importer's job (#253, R-11); this feature shows the
  folders such an import creates.
- The scale is the alpha's: one reader, up to 500 subscriptions and 20,000 items.
- The existing library keeps its feed data (subscriptions, validators, health, folders), and
  backups already include it.

## Traceability *(mandatory)*

- **Release requirements**: R-03, R-04; touches N-06 (responsiveness), N-07 (health not by colour
  alone), N-08 (network never holds the database), N-10 (network traffic statement), and R-13
  (the Mac layout).
- **Issue**: #250
- **Related ADRs**: [ADR-034](../../docs/adr/034-iphone-mac-first-product-direction.md) D-05
  (network at the edges, in `kento-uniffi`) and D-07 (foreground-first refresh);
  [ADR-003](../../docs/adr/003-feed-parsing-strategy-feed-rs.md) (feed parsing);
  [ADR-007](../../docs/adr/007-platform-boundaries.md) (as amended by ADR-034);
  [ADR-019](../../docs/adr/019-uniffi-boundary-and-error-mapping.md) (UniFFI boundary);
  [ADR-025](../../docs/adr/025-background-sync-scheduling-and-offline-policy.md) (background scheduling).

## Current behavior and evidence *(mandatory)*

| Surface | Current behavior | Source |
| --- | --- | --- |
| App facade | No feed methods: the app can't subscribe, list, refresh, or unsubscribe. | `crates/kento-uniffi/src/lib.rs` (`impl Library`, from line 1278) |
| App facade, background | `background_refresh` runs relay sync, not feed refresh; relay sync leaves the app with #259. | `crates/kento-uniffi/src/lib.rs:2189`; `docs/release-alpha.md` containment table |
| App facade, database | One `Mutex<Database>` for the library; every call holds it while it runs. | `crates/kento-uniffi/src/lib.rs:1212` |
| App facade, HTTP | No HTTP client of its own; `reqwest` arrives only through `kento-sync`'s `http` feature (relay). | `crates/kento-uniffi/Cargo.toml`; `crates/kento-sync/Cargo.toml:20` |
| App UI | The inbox filters by source name (the feed's title); no feed list, subscribe, or refresh UI. | `apps/ios/Kento/iOS/Features/Inbox/InboxView.swift:145`; `crates/kento-uniffi/src/lib.rs:1357` |
| Feed parsing | Parses RSS, Atom, and JSON Feed bytes; OPML parse and generate. | `crates/kento-feed/src/parser.rs:51`; `crates/kento-feed/src/opml.rs:76` |
| Feed discovery | Not implemented: the crate's docs mention discovery from `<link>` tags, but there is no code for it. | `crates/kento-feed/src/lib.rs:3-8` |
| Storage | Feeds keep ETag, Last-Modified, failure count, last error, and last successful fetch; folders exist; no "next attempt" time. | `crates/kento-storage/migrations/V2__feed_health_tracking.sql`; `V3__feed_folders.sql`; `crates/kento-storage/src/db.rs:438-476` |
| Storage, health | A health report classifies feeds by failure count and staleness. | `crates/kento-storage/src/db.rs:3033` |
| Storage, links | Item links are unique across the whole library, so an entry whose link is already saved fails to insert. | `crates/kento-storage/migrations/V4__url_unique_index.sql` |
| Storage, unsubscribe | Deleting a feed deletes its item metadata (the link from item to feed, and so the source label) but not the items. | `crates/kento-storage/src/db.rs:430`; `V1__initial_schema.sql:52-58` (`ON DELETE CASCADE`) |
| Backup | Backups include feeds, folders, and feed item metadata. | `crates/kento-storage/src/backup.rs:38-43` |
| CLI (developer tool) | `feed add` and `feed refresh` work: conditional GET, dedup by GUID then link, 30-second timeout; no body-size or redirect limit, no backoff, no discovery; an entry whose link already exists fails that feed's refresh. | `crates/kento-cli/src/main.rs:1208`, `:1234`, `:1337`, `:1379` |

## Data, security, and recovery *(mandatory)*

- **Persisted data and migrations**: Uses the existing subscription, folder, and feed item data.
  Per-feed backoff needs to know when a feed may next be tried automatically; whether that is a
  new stored value (a migration that keeps existing rows) or derived from the failure count and
  last attempt is for the plan. No change to the backup or export formats.
- **Encryption, keys, and secrets**: Unchanged: no keys or secrets; feeds are fetched without
  credentials. (Feeds behind a login are out of scope.)
- **Interruption and recovery**: Each feed's new items and its health are written together, so a
  feed is either fully refreshed or untouched; an interrupted run keeps completed feeds, and the
  next refresh continues. No network wait ever holds the library, so backgrounding, a restore,
  or an import is never blocked by a slow server.
- **Privacy**: Requests carry a generic kento user agent and nothing else identifying; no
  cookies are kept. Logs and errors may contain a feed's address and the server's status, never
  item content. The subscription list stays on the device (sync is R-16).

## Out of scope

- Fetching and extracting the full article for feed items, and retrying pages (R-05, #251).
- OPML import and export UI (import is #253; OPML export already exists).
- Creating, renaming, nesting, or deleting folders, and moving feeds between them, in the app.
- Renaming a subscription, per-feed refresh settings, mute or filter rules, and content rules.
- Feeds that need a login, podcasts and enclosures, newsletters by email.
- Notifications about new items, unread badges on the app icon, widgets.
- Syncing subscriptions between devices (R-16).
- The developer CLI's behaviour (it may share the new code, but isn't changed for its own sake).

## Decisions

### D1: What a new subscription brings in

- **Options**: A: every entry the feed currently lists, as unread inbox items (most feeds list
  10–50); B: only the newest N entries (for example 20), so a long feed doesn't flood the inbox;
  C: nothing at first, only entries published after subscribing.
- **Recommendation**: B with N = 20. A new subscription shows something right away, and a feed
  that lists hundreds of entries can't bury the inbox. Later refreshes add every new entry.
- **Status**: Accepted 2027-01-01 (maintainer), as recommended

### D2: What unsubscribing keeps

- **Options**: A: keep every item from the feed, with its source label; B: keep the items the
  reader acted on (moved out of the inbox, read, highlighted, noted, tagged, or in a
  collection), with their source label, and remove the untouched inbox items; C: ask at
  unsubscribe time, with B as the default.
- **Recommendation**: B. It matches "unsubscribe removes the subscription and keeps saved
  items" (R-03): what the reader kept stays, with its source shown, and the inbox doesn't keep
  filling with a feed they left. Today's storage drops the source label for every item, so this
  needs a change either way.
- **Status**: Accepted 2027-01-01 (maintainer), as recommended

### D3: How often automatic refresh re-checks a feed

- **Options**: A: every launch and foreground refreshes every feed not in backoff; B: automatic
  refresh skips feeds checked in the last 15 minutes, pull to refresh checks every feed not in
  backoff, and a single-feed refresh always runs; C: as B with 30 minutes.
- **Recommendation**: B. Switching apps often would otherwise re-fetch hundreds of feeds many
  times an hour, which is slow, wasteful on mobile data, and unfriendly to small servers.
  Backoff after failures doubles from 15 minutes up to a ceiling of 24 hours, and a server's
  own "retry after" wins when it's longer.
- **Status**: Accepted 2027-01-01 (maintainer), as recommended

### D4: Background refresh in this feature

- **Options**: A: include best-effort background refresh on iPhone now (FR-018); B: leave it to
  a later issue, so this feature is foreground only.
- **Recommendation**: A, kept small: the system decides when, refresh stops cleanly when its
  time runs out (FR-017), and nothing relies on it. It gives the reader new items on open more
  often. The existing relay-sync background task is left alone (removed by #259).
- **Status**: Accepted 2027-01-01 (maintainer), as recommended

## Approval

| Date | Gate | Decision |
| --- | --- | --- |
| 2027-01-01 | Spec | Accepted by the maintainer, with D1–D4 as recommended. Planning not yet authorized. |
