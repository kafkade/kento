//! A refresh in three steps (research R10, R11): plan with the database
//! locked briefly, fetch with no lock on a small worker pool, then apply each
//! feed's result in its own transaction as it arrives.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::Ordering;
use std::sync::{Condvar, Mutex, PoisonError, mpsc};
use std::thread;

use kento_core::feed_schedule::{self, RefreshTrigger as Due};
use kento_core::model::Feed as CoreFeed;
use kento_storage::{FeedApplied, FeedFetchResult};
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

use super::fetch::{FetchError, Fetcher, Validators, host_of};
use super::{FeedFailure, FeedRefreshReport, RefreshTrigger, fetched_result, parse};
use crate::Library;

const NOT_IN_LIBRARY: &str = "This feed isn't in your library.";

/// Clears the library's "refresh running" flag when the refresh ends.
struct Running<'a>(&'a Library);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.feeds.running.store(false, Ordering::SeqCst);
    }
}

/// One feed to fetch.
struct Job {
    feed: CoreFeed,
    host: String,
}

/// One feed's fetch, as sent from a worker to the applying thread.
struct Done {
    feed: CoreFeed,
    result: Result<FeedFetchResult, FetchError>,
    /// `false` if the refresh was cancelled before the fetch finished: the
    /// result is then dropped (R11).
    before_cancel: bool,
}

/// Jobs waiting, and requests in flight per host.
struct Queue {
    pending: VecDeque<Job>,
    per_host: HashMap<String, usize>,
}

pub(super) fn run(library: &Library, trigger: &RefreshTrigger) -> FeedRefreshReport {
    let feeds = &library.feeds;
    if feeds
        .running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return FeedRefreshReport {
            already_running: true,
            ..FeedRefreshReport::default()
        };
    }
    let _running = Running(library);
    feeds.cancel.store(false, Ordering::SeqCst);

    let mut report = FeedRefreshReport::default();
    let Some((due, generation)) = plan(library, trigger, &mut report) else {
        return report;
    };
    if due.is_empty() {
        return report;
    }
    let Ok(fetcher) = feeds.fetcher() else {
        report.offline = true;
        return report;
    };

    let (tx, rx) = mpsc::channel::<Done>();
    let workers = fetcher.policy().max_concurrent.clamp(1, due.len());
    let queue = Mutex::new(Queue {
        pending: due
            .into_iter()
            .map(|feed| Job {
                host: Url::parse(&feed.url).map_or_else(|_| String::new(), |u| host_of(&u)),
                feed,
            })
            .collect(),
        per_host: HashMap::new(),
    });
    let wake = Condvar::new();

    let mut offline: Vec<(CoreFeed, FetchError)> = Vec::new();
    let mut attempted = 0u32;
    let mut stale = false;
    thread::scope(|scope| {
        for _ in 0..workers {
            let tx = tx.clone();
            let (queue, wake, fetcher) = (&queue, &wake, &fetcher);
            scope.spawn(move || worker(library, fetcher, queue, wake, &tx));
        }
        drop(tx);

        for done in rx {
            if !done.before_cancel {
                continue;
            }
            attempted += 1;
            let result = match done.result {
                Err(err) if err.is_offline() => {
                    offline.push((done.feed, err));
                    continue;
                }
                Err(err) => FeedFetchResult::Failed {
                    reason: err.reason(),
                    retry_after: err.retry_after(),
                },
                Ok(result) => result,
            };
            if !stale {
                stale = !apply(library, generation, &done.feed, &result, &mut report);
            }
        }
    });

    report.feeds_checked = attempted;
    report.cancelled = feeds.cancel.load(Ordering::SeqCst);
    if attempted > 0 && offline.len() == usize::try_from(attempted).unwrap_or(usize::MAX) {
        // Every fetch couldn't connect: the device is offline, so no feed's
        // health changes (research R4).
        report.offline = true;
    } else {
        for (feed, err) in offline {
            if stale {
                break;
            }
            let result = FeedFetchResult::Failed {
                reason: err.reason(),
                retry_after: None,
            };
            stale = !apply(library, generation, &feed, &result, &mut report);
        }
    }
    report
}

/// Choose the due feeds, with the database locked briefly. `None` when the
/// refresh ends here (an unknown `OneFeed`).
fn plan(
    library: &Library,
    trigger: &RefreshTrigger,
    report: &mut FeedRefreshReport,
) -> Option<(Vec<CoreFeed>, u64)> {
    let now = OffsetDateTime::now_utc();
    let db = library.lock();
    let generation = library.feeds.generation();
    let feeds = db.list_feeds().unwrap_or_default();
    let (candidates, due_rule) = match trigger {
        RefreshTrigger::Automatic => (feeds, Due::Automatic),
        RefreshTrigger::AllFeeds => (feeds, Due::AllFeeds),
        RefreshTrigger::OneFeed { feed_id } => {
            let wanted = Uuid::parse_str(feed_id).ok();
            let one: Vec<CoreFeed> = feeds.into_iter().filter(|f| Some(f.id) == wanted).collect();
            if one.is_empty() {
                report.failures.push(FeedFailure {
                    feed_id: feed_id.clone(),
                    title: String::new(),
                    reason: NOT_IN_LIBRARY.to_owned(),
                });
                return None;
            }
            (one, Due::OneFeed)
        }
    };
    let total = candidates.len();
    let due: Vec<CoreFeed> = candidates
        .into_iter()
        .filter(|f| feed_schedule::is_due(f, due_rule, now))
        .collect();
    report.feeds_skipped = u32::try_from(total - due.len()).unwrap_or(u32::MAX);
    Some((due, generation))
}

/// Take jobs until none are left or the refresh is cancelled; at most
/// `max_per_host` requests to one host at a time.
fn worker(
    library: &Library,
    fetcher: &Fetcher,
    queue: &Mutex<Queue>,
    wake: &Condvar,
    tx: &mpsc::Sender<Done>,
) {
    let cancel = &library.feeds.cancel;
    let per_host = fetcher.policy().max_per_host.max(1);
    loop {
        let job = {
            let mut q = queue.lock().unwrap_or_else(PoisonError::into_inner);
            loop {
                if cancel.load(Ordering::SeqCst) || q.pending.is_empty() {
                    break None;
                }
                let free = q
                    .pending
                    .iter()
                    .position(|j| q.per_host.get(&j.host).copied().unwrap_or(0) < per_host);
                if let Some(job) = free.and_then(|i| q.pending.remove(i)) {
                    *q.per_host.entry(job.host.clone()).or_default() += 1;
                    break Some(job);
                }
                q = wake.wait(q).unwrap_or_else(PoisonError::into_inner);
            }
        };
        let Some(job) = job else {
            wake.notify_all();
            return;
        };

        let result = fetch_one(fetcher, &job.feed);
        let before_cancel = !cancel.load(Ordering::SeqCst);
        {
            let mut q = queue.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(n) = q.per_host.get_mut(&job.host) {
                *n = n.saturating_sub(1);
            }
        }
        wake.notify_all();
        if tx
            .send(Done {
                feed: job.feed,
                result,
                before_cancel,
            })
            .is_err()
        {
            return;
        }
    }
}

/// Fetch and parse one feed, with no lock held.
fn fetch_one(fetcher: &Fetcher, feed: &CoreFeed) -> Result<FeedFetchResult, FetchError> {
    let url = Url::parse(&feed.url).map_err(|_| FetchError::BadAddress)?;
    let validators = Validators {
        etag: feed.etag.as_deref(),
        last_modified: feed.last_modified_header.as_deref(),
    };
    let response = fetcher.get(&url, validators, fetcher.policy().max_feed_bytes)?;
    if response.not_modified {
        return Ok(FeedFetchResult::NotModified);
    }
    let parsed = parse(&response).ok_or(FetchError::NotAFeed)?;
    Ok(fetched_result(&response, parsed))
}

/// Apply one feed's result in one transaction, unless the library was
/// replaced since the plan. Returns `false` when it was (the refresh's
/// remaining results are then dropped).
fn apply(
    library: &Library,
    generation: u64,
    feed: &CoreFeed,
    result: &FeedFetchResult,
    report: &mut FeedRefreshReport,
) -> bool {
    let db = library.lock();
    if library.feeds.generation() != generation {
        return false;
    }
    let failure = match result {
        FeedFetchResult::Failed { reason, .. } => Some(reason.clone()),
        _ => None,
    };
    match db.apply_feed_fetch(feed.id, result, OffsetDateTime::now_utc()) {
        Ok(FeedApplied::Applied { new_items }) => {
            report.new_items += new_items;
            if matches!(result, FeedFetchResult::NotModified) {
                report.feeds_not_modified += 1;
            }
            if let Some(reason) = failure {
                report.failures.push(FeedFailure {
                    feed_id: feed.id.to_string(),
                    title: feed.title.clone(),
                    reason,
                });
            }
        }
        // Unsubscribed or removed during the refresh.
        Ok(FeedApplied::NothingToDo) => {}
        Err(_) => report.failures.push(FeedFailure {
            feed_id: feed.id.to_string(),
            title: feed.title.clone(),
            reason: "kento couldn't save this feed's new items.".to_owned(),
        }),
    }
    true
}
