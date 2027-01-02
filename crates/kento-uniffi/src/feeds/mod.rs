//! Feed subscribe, refresh, health, and unsubscribe across the UniFFI
//! boundary (spec 002, contracts/ffi-feeds.md, ADR-037).
//!
//! HTTP happens only here, at the edge (ADR-034 D-05). The database lock is
//! never held while fetching: subscribe fetches first and writes after, and a
//! refresh runs plan → fetch → apply ([`refresh`]).

pub(crate) mod fetch;
mod refresh;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use kento_core::model::{Feed as CoreFeed, FeedFolder as CoreFeedFolder};
use kento_feed::ParsedFeed;
use kento_storage::{FeedEntry, FeedFetchResult, FeedSubscribed};
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

use crate::{ContentItem, KentoError, Library, Lookups, millis, parse_uuid};
use fetch::{FetchError, FetchPolicy, Fetched, Fetcher, Validators};

/// How a feed is doing, as the reader sees it (data-model.md "Health shown
/// to the reader").
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FeedHealth {
    /// Never fetched successfully, and no failure yet.
    NeverUpdated,
    /// The last fetch worked.
    Ok,
    /// The last fetch, or several, failed.
    Failing,
}

/// A subscribed feed.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FeedSubscription {
    /// Stable UUID, as a string.
    pub id: String,
    /// The feed's title.
    pub title: String,
    /// The feed's address.
    pub url: String,
    /// The site the feed belongs to, if it says.
    pub site_url: Option<String>,
    /// The folder the feed is in, if any.
    pub folder_id: Option<String>,
    /// How the feed is doing.
    pub health: FeedHealth,
    /// Failed fetches in a row.
    pub consecutive_failures: u32,
    /// Plain words (data-model "Failure reasons"); None unless Failing.
    pub last_error: Option<String>,
    /// When the feed was last fetched successfully (epoch millis).
    pub last_success_at_millis: Option<i64>,
    /// Set while backing off; the UI may show "next try …" (epoch millis).
    pub next_attempt_at_millis: Option<i64>,
}

/// A folder of feeds.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FeedFolderView {
    /// Stable UUID, as a string.
    pub id: String,
    /// The folder's name.
    pub name: String,
    /// The parent folder, for nested folders.
    pub parent_id: Option<String>,
}

/// A feed a web page advertises.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FeedCandidate {
    /// The feed's address.
    pub url: String,
    /// The page's name for the feed, if any.
    pub title: Option<String>,
    /// Some when the reader already follows this candidate.
    pub subscribed_feed_id: Option<String>,
}

/// What [`Library::subscribe`] did.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SubscribeOutcome {
    /// Subscribed (new or revived); `new_items` were added to the inbox (≤ 20, D1).
    Subscribed {
        /// The feed.
        feed: FeedSubscription,
        /// Items added to the inbox.
        new_items: u32,
    },
    /// The address was a page advertising several feeds; call `subscribe` with one `url`.
    ChooseFeed {
        /// The feeds the page advertises, in its order.
        candidates: Vec<FeedCandidate>,
    },
}

/// Why [`Library::subscribe`] didn't subscribe. Each case has a message the
/// app can show inline.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum SubscribeError {
    /// The address isn't an `http` or `https` web address.
    #[error("{message}")]
    InvalidAddress {
        /// Plain words.
        message: String,
    },
    /// The reader already follows this feed.
    #[error("already subscribed")]
    AlreadySubscribed {
        /// The feed's id.
        feed_id: String,
        /// The feed's title.
        title: String,
    },
    /// The device couldn't connect.
    #[error("offline")]
    Offline,
    /// The server took too long, or redirected too many times.
    #[error("{message}")]
    Unreachable {
        /// Plain words.
        message: String,
    },
    /// The server answered with an error status.
    #[error("{message}")]
    HttpStatus {
        /// The HTTP status.
        status: u16,
        /// Plain words.
        message: String,
    },
    /// The address answered, but not with a feed or a web page.
    #[error("{message}")]
    NotAFeed {
        /// Plain words.
        message: String,
    },
    /// The address is a web page that advertises no feed.
    #[error("{message}")]
    NoFeedFound {
        /// Plain words.
        message: String,
    },
    /// The feed or page is larger than kento accepts.
    #[error("{message}")]
    TooLarge {
        /// Plain words.
        message: String,
    },
    /// Saving the subscription failed.
    #[error("{message}")]
    Storage {
        /// Plain words.
        message: String,
    },
}

impl From<FetchError> for SubscribeError {
    fn from(err: FetchError) -> Self {
        let message = err.reason();
        match err {
            FetchError::Offline { .. } => Self::Offline,
            FetchError::TimedOut { .. } | FetchError::TooManyRedirects { .. } => {
                Self::Unreachable { message }
            }
            FetchError::Http { status, .. } => Self::HttpStatus { status, message },
            FetchError::TooLarge { .. } => Self::TooLarge { message },
            FetchError::NotAFeed => Self::NotAFeed {
                message: NOT_A_FEED.to_owned(),
            },
            FetchError::BadAddress => Self::InvalidAddress { message },
        }
    }
}

impl From<kento_storage::StorageError> for SubscribeError {
    fn from(err: kento_storage::StorageError) -> Self {
        Self::Storage {
            message: err.to_string(),
        }
    }
}

const NOT_A_FEED: &str = "This address isn't a feed.";
const NO_FEED_FOUND: &str = "This page doesn't list a feed.";
const LIBRARY_CHANGED: &str = "The library changed while subscribing; try again.";

/// What started a refresh.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum RefreshTrigger {
    /// Launch, foreground, background: due feeds not checked in the last 15 minutes (D3).
    Automatic,
    /// Pull to refresh / Refresh command: every feed not backing off.
    AllFeeds,
    /// One feed, now, even if backing off (FR-009).
    OneFeed {
        /// The feed's id.
        feed_id: String,
    },
}

/// A feed that failed during a refresh.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FeedFailure {
    /// The feed's id.
    pub feed_id: String,
    /// The feed's title.
    pub title: String,
    /// Plain words.
    pub reason: String,
}

/// What a refresh did.
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct FeedRefreshReport {
    /// Feeds fetched.
    pub feeds_checked: u32,
    /// Feeds that answered 304 Not Modified.
    pub feeds_not_modified: u32,
    /// Feeds not due (fresh or backing off).
    pub feeds_skipped: u32,
    /// Items added to the inbox.
    pub new_items: u32,
    /// Feeds that failed.
    pub failures: Vec<FeedFailure>,
    /// Every attempted fetch couldn't connect: no feed's health changed (FR-014).
    pub offline: bool,
    /// Stopped by `cancel_feed_refresh`; completed feeds were kept (FR-017).
    pub cancelled: bool,
    /// Another refresh was running; this call did nothing.
    pub already_running: bool,
}

/// What [`Library::unsubscribe`] removed and kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct UnsubscribeSummary {
    /// Untouched items removed from the inbox.
    pub removed_items: u32,
    /// Items the reader acted on, kept with their source label.
    pub kept_items: u32,
}

/// The library's feed-fetching state.
pub(crate) struct FeedState {
    /// Incremented when a restore or undo replaces the library; a fetch that
    /// started under an older generation is discarded.
    generation: AtomicU64,
    /// `true` while a refresh runs.
    running: AtomicBool,
    /// Set to stop the running refresh.
    cancel: AtomicBool,
    policy: Mutex<FetchPolicy>,
    fetcher: Mutex<Option<Arc<Fetcher>>>,
}

impl Default for FeedState {
    fn default() -> Self {
        Self {
            generation: AtomicU64::new(0),
            running: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
            policy: Mutex::new(FetchPolicy::default()),
            fetcher: Mutex::new(None),
        }
    }
}

impl FeedState {
    /// Stop the running refresh, if any.
    pub(crate) fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    /// The library was replaced (restore or undo): discard fetches in flight.
    /// Call with the database lock held.
    pub(crate) fn library_replaced(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.cancel();
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// The shared client, built on first use.
    fn fetcher(&self) -> Result<Arc<Fetcher>, FetchError> {
        let mut slot = self.fetcher.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(fetcher) = slot.as_ref() {
            return Ok(Arc::clone(fetcher));
        }
        let policy = self
            .policy
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let fetcher = Arc::new(Fetcher::new(policy).map_err(|_| FetchError::Offline {
            host: "the network".to_owned(),
        })?);
        *slot = Some(Arc::clone(&fetcher));
        Ok(fetcher)
    }

    #[cfg(feature = "test-support")]
    fn set_policy(&self, policy: FetchPolicy) {
        *self.policy.lock().unwrap_or_else(PoisonError::into_inner) = policy;
        *self.fetcher.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

#[cfg(feature = "test-support")]
impl Library {
    /// Use `policy` for this library's fetches (tests only: short limits).
    pub fn set_fetch_policy_for_tests(&self, policy: FetchPolicy) {
        self.feeds.set_policy(policy);
    }
}

fn subscription(feed: &CoreFeed) -> FeedSubscription {
    let health = if feed.error_count > 0 {
        FeedHealth::Failing
    } else if feed.last_successful_fetch_at.is_none() {
        FeedHealth::NeverUpdated
    } else {
        FeedHealth::Ok
    };
    FeedSubscription {
        id: feed.id.to_string(),
        title: feed.title.clone(),
        url: feed.url.clone(),
        site_url: feed.site_url.clone(),
        folder_id: feed.folder_id.map(|id| id.to_string()),
        health,
        consecutive_failures: u32::try_from(feed.error_count).unwrap_or(0),
        last_error: (health == FeedHealth::Failing)
            .then(|| feed.last_error.clone())
            .flatten(),
        last_success_at_millis: feed.last_successful_fetch_at.map(millis),
        next_attempt_at_millis: feed.next_attempt_at.map(millis),
    }
}

fn folder_view(folder: CoreFeedFolder) -> FeedFolderView {
    FeedFolderView {
        id: folder.id.to_string(),
        name: folder.name,
        parent_id: folder.parent_id.map(|id| id.to_string()),
    }
}

/// Entries ready to store: links resolved against the feed's address and
/// canonicalised (research R7), and HTML turned into text.
fn entries_from(parsed: ParsedFeed, base: &Url) -> Vec<FeedEntry> {
    let text = |html: Option<String>| {
        html.map(|h| kento_feed::html_to_text(&h))
            .filter(|t| !t.is_empty())
    };
    parsed
        .entries
        .into_iter()
        .map(|entry| {
            let url = entry
                .url
                .as_deref()
                .and_then(|link| base.join(link.trim()).ok())
                .and_then(|link| kento_extract::canonicalize_url(link.as_str()).ok());
            let title = entry.title.trim();
            let title = if title.is_empty() {
                url.clone().unwrap_or_else(|| "Untitled".to_owned())
            } else {
                title.to_owned()
            };
            FeedEntry {
                guid: entry
                    .guid
                    .map(|g| g.trim().to_owned())
                    .filter(|g| !g.is_empty()),
                url,
                title,
                author: entry.author,
                summary: text(entry.summary),
                content_text: text(entry.content),
                published_at: entry.published_at.or(entry.updated_at),
            }
        })
        .collect()
}

/// Parse a fetched feed body; `None` if it isn't a feed.
fn parse(fetched: &Fetched) -> Option<ParsedFeed> {
    kento_feed::parse_feed_as_published(&fetched.body, fetched.url.as_str()).ok()
}

/// The fetch result to store for a parsed feed.
fn fetched_result(fetched: &Fetched, parsed: ParsedFeed) -> FeedFetchResult {
    FeedFetchResult::Fetched {
        entries: entries_from(parsed, &fetched.url),
        etag: fetched.etag.clone(),
        last_modified: fetched.last_modified.clone(),
        new_url: fetched.moved_permanently.then(|| fetched.url.to_string()),
    }
}

impl Library {
    /// The subscribed feed with address `url`, if any.
    fn active_feed_at(&self, url: &str) -> Result<Option<CoreFeed>, SubscribeError> {
        Ok(self
            .lock()
            .get_feed_by_url(url)?
            .filter(|f| f.unsubscribed_at.is_none()))
    }

    fn already_subscribed(feed: &CoreFeed) -> SubscribeError {
        SubscribeError::AlreadySubscribed {
            feed_id: feed.id.to_string(),
            title: feed.title.clone(),
        }
    }

    /// Subscribe steps 2–7 for `url`; `discover` allows step 6 (once).
    fn subscribe_url(&self, url: &Url, discover: bool) -> Result<SubscribeOutcome, SubscribeError> {
        if let Some(existing) = self.active_feed_at(url.as_str())? {
            return Err(Self::already_subscribed(&existing));
        }
        let generation = self.feeds.generation();
        let fetcher = self.feeds.fetcher()?;
        let limit = fetcher.policy().max_feed_bytes;
        let response = fetcher.get(url, Validators::default(), limit)?;
        if let Some(existing) = self.active_feed_at(response.url.as_str())? {
            return Err(Self::already_subscribed(&existing));
        }

        if let Some(parsed) = parse(&response) {
            return self.subscribe_parsed(url, &response, parsed, generation);
        }
        if !response.is_html() {
            return Err(SubscribeError::NotAFeed {
                message: NOT_A_FEED.to_owned(),
            });
        }
        let page_limit = fetcher.policy().max_page_bytes;
        if u64::try_from(response.body.len()).unwrap_or(u64::MAX) > page_limit {
            return Err(FetchError::TooLarge { limit: page_limit }.into());
        }
        let candidates = kento_feed::discover(&response.body, response.url.as_str());
        match candidates.as_slice() {
            [] => Err(SubscribeError::NoFeedFound {
                message: NO_FEED_FOUND.to_owned(),
            }),
            [only] if discover => match Url::parse(&only.url) {
                Ok(url) => self.subscribe_url(&url, false),
                Err(_) => Err(SubscribeError::NoFeedFound {
                    message: NO_FEED_FOUND.to_owned(),
                }),
            },
            [_] => Err(SubscribeError::NotAFeed {
                message: NOT_A_FEED.to_owned(),
            }),
            several => {
                let db = self.lock();
                let mut out = Vec::with_capacity(several.len());
                for candidate in several {
                    let subscribed_feed_id = db
                        .get_feed_by_url(&candidate.url)?
                        .filter(|f| f.unsubscribed_at.is_none())
                        .map(|f| f.id.to_string());
                    out.push(FeedCandidate {
                        url: candidate.url.clone(),
                        title: candidate.title.clone(),
                        subscribed_feed_id,
                    });
                }
                Ok(SubscribeOutcome::ChooseFeed { candidates: out })
            }
        }
    }

    /// Subscribe step 5: store the feed and its first fetch.
    fn subscribe_parsed(
        &self,
        requested: &Url,
        fetched: &Fetched,
        parsed: ParsedFeed,
        generation: u64,
    ) -> Result<SubscribeOutcome, SubscribeError> {
        let now = OffsetDateTime::now_utc();
        // A temporary redirect keeps the address the reader gave.
        let address = if fetched.moved_permanently || fetched.url == *requested {
            fetched.url.to_string()
        } else {
            requested.to_string()
        };
        let title = match parsed.title.trim() {
            "" | "Untitled Feed" => fetch::host_of(&fetched.url),
            title => title.to_owned(),
        };
        let feed = CoreFeed {
            id: Uuid::new_v4(),
            title,
            url: address,
            site_url: parsed.site_url.clone(),
            description: parsed.description.clone(),
            etag: None,
            last_modified_header: None,
            error_count: 0,
            last_error: None,
            last_fetched_at: None,
            last_successful_fetch_at: None,
            folder_id: None,
            created_at: now,
            updated_at: now,
            unsubscribed_at: None,
            next_attempt_at: None,
            needs_first_fetch: true,
        };
        let mut result = fetched_result(fetched, parsed);
        if let FeedFetchResult::Fetched { new_url, .. } = &mut result {
            *new_url = None;
        }

        let db = self.lock();
        if self.feeds.generation() != generation {
            return Err(SubscribeError::Storage {
                message: LIBRARY_CHANGED.to_owned(),
            });
        }
        match db.subscribe_feed(&feed, &result, now)? {
            FeedSubscribed::Subscribed { feed_id, new_items } => Ok(SubscribeOutcome::Subscribed {
                feed: subscription(&db.get_feed(feed_id)?),
                new_items,
            }),
            FeedSubscribed::AlreadySubscribed(existing) => Err(Self::already_subscribed(&existing)),
        }
    }
}

#[uniffi::export]
impl Library {
    /// Subscribed feeds, by title (case-insensitive). Never touches the
    /// network.
    #[must_use]
    pub fn feeds(&self) -> Vec<FeedSubscription> {
        let mut feeds: Vec<FeedSubscription> = self
            .lock()
            .list_feeds()
            .unwrap_or_default()
            .iter()
            .map(subscription)
            .collect();
        feeds.sort_by_cached_key(|f| f.title.to_lowercase());
        feeds
    }

    /// Every feed folder; the app hides empty ones.
    #[must_use]
    pub fn feed_folders(&self) -> Vec<FeedFolderView> {
        self.lock()
            .list_feed_folders()
            .unwrap_or_default()
            .into_iter()
            .map(folder_view)
            .collect()
    }

    /// A feed's items, newest first, in any status.
    ///
    /// # Errors
    ///
    /// [`KentoError::InvalidInput`] for a malformed id, [`KentoError::NotFound`]
    /// for an unknown feed.
    #[allow(clippy::needless_pass_by_value)] // owned args are the idiomatic UniFFI signature
    pub fn items_in_feed(&self, feed_id: String) -> Result<Vec<ContentItem>, KentoError> {
        let id = parse_uuid(&feed_id)?;
        let db = self.lock();
        db.get_feed(id)?;
        let lookups = Lookups::build(&db)?;
        Ok(db
            .list_items_in_feed(id)?
            .iter()
            .map(|item| lookups.item_view(item))
            .collect())
    }

    /// Subscribe to the feed at `address`, or to the feed a web page at
    /// `address` advertises (contracts/ffi-feeds.md "Subscribe"). Blocks for
    /// the network; the database lock isn't held while fetching.
    ///
    /// # Errors
    ///
    /// A [`SubscribeError`] naming why nothing was subscribed.
    #[allow(clippy::needless_pass_by_value)] // owned args are the idiomatic UniFFI signature
    pub fn subscribe(&self, address: String) -> Result<SubscribeOutcome, SubscribeError> {
        let url =
            fetch::normalize_address(&address).ok_or_else(|| SubscribeError::InvalidAddress {
                message: FetchError::BadAddress.reason(),
            })?;
        self.subscribe_url(&url, true)
    }

    /// Unsubscribe from a feed (D2): untouched items are removed, items the
    /// reader acted on are kept with their source label.
    ///
    /// # Errors
    ///
    /// [`KentoError::InvalidInput`] for a malformed id, [`KentoError::NotFound`]
    /// for an unknown feed, or [`KentoError::Storage`].
    #[allow(clippy::needless_pass_by_value)] // owned args are the idiomatic UniFFI signature
    pub fn unsubscribe(&self, feed_id: String) -> Result<UnsubscribeSummary, KentoError> {
        let id = parse_uuid(&feed_id)?;
        let counts = self
            .lock()
            .unsubscribe_feed(id, OffsetDateTime::now_utc())?;
        Ok(UnsubscribeSummary {
            removed_items: counts.removed,
            kept_items: counts.kept,
        })
    }

    /// Refresh feeds: plan → fetch → apply (research R10). Never errors:
    /// per-feed failures are in the report. One refresh runs at a time.
    #[must_use]
    #[allow(clippy::needless_pass_by_value)] // owned args are the idiomatic UniFFI signature
    pub fn refresh_feeds(&self, trigger: RefreshTrigger) -> FeedRefreshReport {
        refresh::run(self, &trigger)
    }

    /// Stop the running refresh, if any; returns at once. Feeds already
    /// fetched are kept.
    pub fn cancel_feed_refresh(&self) {
        self.feeds.cancel();
    }
}
