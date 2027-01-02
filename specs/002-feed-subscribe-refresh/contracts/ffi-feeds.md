# Contract: feed calls in the UniFFI facade (`kento-uniffi` → `KentoKit`)

Part of [plan.md](plan.md). It adds methods on `Library` plus their records, and changes no
existing signature. All calls are synchronous (ADR-019), and the app calls them off the main
actor. Times are Unix epoch milliseconds. IDs are UUID strings. No call panics across the FFI.

## Records and enums

```rust
#[derive(uniffi::Enum)]
pub enum FeedHealth { NeverUpdated, Ok, Failing }

#[derive(uniffi::Record)]
pub struct FeedSubscription {
    pub id: String,
    pub title: String,
    pub url: String,
    pub site_url: Option<String>,
    pub folder_id: Option<String>,
    pub health: FeedHealth,
    pub consecutive_failures: u32,
    /// Plain words (data-model "Failure reasons"); None unless Failing.
    pub last_error: Option<String>,
    pub last_success_at_millis: Option<i64>,
    /// Set while backing off; the UI may show "next try …".
    pub next_attempt_at_millis: Option<i64>,
}

#[derive(uniffi::Record)]
pub struct FeedFolderView { pub id: String, pub name: String, pub parent_id: Option<String> }

#[derive(uniffi::Record)]
pub struct FeedCandidate {
    pub url: String,
    pub title: Option<String>,
    /// Some when the reader already follows this candidate.
    pub subscribed_feed_id: Option<String>,
}

#[derive(uniffi::Enum)]
pub enum SubscribeOutcome {
    /// Subscribed (new or revived); `new_items` were added to the inbox (≤ 20, D1).
    Subscribed { feed: FeedSubscription, new_items: u32 },
    /// The address was a page advertising several feeds; call `subscribe` with one `url`.
    ChooseFeed { candidates: Vec<FeedCandidate> },
}

#[derive(uniffi::Error, thiserror::Error, Debug)]
pub enum SubscribeError {
    #[error("{message}")] InvalidAddress { message: String },
    #[error("already subscribed")] AlreadySubscribed { feed_id: String, title: String },
    #[error("offline")] Offline,
    #[error("{message}")] Unreachable { message: String },   // timeout, too many redirects
    #[error("{message}")] HttpStatus { status: u16, message: String },
    #[error("{message}")] NotAFeed { message: String },       // a feed address that doesn't parse
    #[error("{message}")] NoFeedFound { message: String },    // a page advertising no feed
    #[error("{message}")] TooLarge { message: String },
    #[error("{message}")] Storage { message: String },
}

#[derive(uniffi::Enum)]
pub enum RefreshTrigger {
    /// Launch, foreground, background: due feeds not checked in the last 15 minutes (D3).
    Automatic,
    /// Pull to refresh / Refresh command: every feed not backing off.
    AllFeeds,
    /// One feed, now, even if backing off (FR-009).
    OneFeed { feed_id: String },
}

#[derive(uniffi::Record)]
pub struct FeedFailure { pub feed_id: String, pub title: String, pub reason: String }

#[derive(uniffi::Record)]
pub struct FeedRefreshReport {
    pub feeds_checked: u32,
    pub feeds_not_modified: u32,
    pub feeds_skipped: u32,       // not due (fresh or backing off)
    pub new_items: u32,
    pub failures: Vec<FeedFailure>,
    /// Every attempted fetch couldn't connect: no feed's health changed (FR-014).
    pub offline: bool,
    /// Stopped by `cancel_feed_refresh`; completed feeds were kept (FR-017).
    pub cancelled: bool,
    /// Another refresh was running; this call did nothing.
    pub already_running: bool,
}
```

## Methods on `Library`

| Method | Returns | Behaviour |
| --- | --- | --- |
| `feeds()` | `Vec<FeedSubscription>` | Subscribed feeds only, by title (case-insensitive). Never touches the network. |
| `feed_folders()` | `Vec<FeedFolderView>` | All folders; the app hides empty ones. |
| `items_in_feed(feed_id: String)` | `Result<Vec<ContentItem>, KentoError>` | The feed's items, newest first, any status (PD-1: tapping a feed shows its items). Unknown id → `NotFound`. |
| `subscribe(address: String)` | `Result<SubscribeOutcome, SubscribeError>` | See [Subscribe](#subscribe). Blocks for the network (≤ about 60 s worst case: discovery page, then feed). Never holds the database lock while fetching. |
| `unsubscribe(feed_id: String)` | `Result<UnsubscribeSummary, KentoError>` | D2 in one transaction (data model). `UnsubscribeSummary { removed_items: u32, kept_items: u32 }`. Unknown id → `NotFound`. |
| `refresh_feeds(trigger: RefreshTrigger)` | `FeedRefreshReport` | Plan → fetch → apply (research R10). Never errors: per-feed failures are in the report; an unknown `OneFeed` id is a report with one failure "This feed isn't in your library." |
| `cancel_feed_refresh()` | `()` | Sets the cancel flag of the running refresh, if any; returns at once. |

Restore interaction: `commit_restore` and `undo_restore` (spec 001) increment the library's
generation and cancel a running refresh. A refresh's results from before the swap are
discarded. `subscribe` re-checks the generation before it writes and returns `Storage`
("The library changed while subscribing; try again.") when it has changed.

## Subscribe

1. Normalise the address: trim it, and add `https://` when it has no scheme. Anything that
   isn't `http` or `https` after that, or doesn't parse, is `InvalidAddress`.
2. If an active feed's `url` equals the address, the result is `AlreadySubscribed`, and no
   network is used.
3. Fetch the address under the policy in research R3.
   - Connection failure: `Offline`.
   - Timeout or too many redirects: `Unreachable`.
   - A status other than 2xx: `HttpStatus`.
   - A body over the limit: `TooLarge`.
4. If the final URL is an active feed's `url`, the result is `AlreadySubscribed`.
5. If the body parses as a feed, subscribe to it:
   - Insert the feed, or revive an unsubscribed row with the same `url`, with
     `needs_first_fetch` set.
   - Apply the body as the first fetch (D1, at most 20 items).
   - Return `Subscribed`.
6. Otherwise, if the response is HTML, run `kento_feed::discover`:
   - No candidates: `NoFeedFound`.
   - One candidate: go back to step 2 with the candidate's address, once only.
   - Several: `ChooseFeed`, with the candidates the reader already follows marked.
7. Otherwise: `NotAFeed`.

## KentoKit

`KentoKit` re-exports the generated types. Convenience helpers go in
`apps/ios/KentoKit/Sources/KentoKit/Conveniences.swift`, following the existing pattern: a
`Date` accessor for each `*_millis` field, and `FeedHealth.isFailing`. There is no
hand-written FFI glue.

## Tests of this contract

These are in `crates/kento-uniffi/tests/feeds.rs`, against the fixture server (research R13):

- every subscribe path above;
- every `RefreshTrigger`;
- 304 and the validators sent;
- D1's limit of 20 with no re-adding later;
- a link already in the library;
- the offline run;
- backoff and `Retry-After`;
- a permanent redirect updating the URL, and a temporary one not updating it;
- the redirect limit, the size limit, and the time limit;
- that the database isn't held during a fetch (`inbox()` returns while the server stalls);
- cancel mid-run;
- a restore during a fetch;
- unsubscribe D2 for each "kept" condition, and resubscribe.

A KentoKit `swift test` covers the generated Swift surface. It checks that the new types are
available and that the `Date` helpers work, without network.
