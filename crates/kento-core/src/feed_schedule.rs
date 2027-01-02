//! When feeds are refreshed, how failing feeds back off, and which entries a
//! first fetch keeps (spec 002 D1 and D3, research R5 and R6). Pure rules: no
//! I/O, and the caller passes the current time.

use time::{Duration, OffsetDateTime};

use crate::model::Feed;

/// An automatic refresh skips feeds checked more recently than this (D3).
pub const AUTOMATIC_INTERVAL: Duration = Duration::minutes(15);
/// Backoff after the first failure in a row; it doubles with each one.
pub const BACKOFF_BASE: Duration = Duration::minutes(15);
/// The longest backoff from failures alone.
pub const BACKOFF_MAX: Duration = Duration::hours(24);
/// The longest wait a server's `Retry-After` can ask for.
pub const RETRY_AFTER_MAX: Duration = Duration::days(7);
/// How many entries a feed's first fetch adds (D1).
pub const FIRST_FETCH_LIMIT: usize = 20;

/// What started a refresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshTrigger {
    /// Launch, foreground, or background: due feeds not checked in the last
    /// [`AUTOMATIC_INTERVAL`].
    Automatic,
    /// Pull to refresh or the Refresh command: every feed not backing off.
    AllFeeds,
    /// One feed the reader asked for, now, even if it is backing off.
    OneFeed,
}

/// Whether `feed` should be fetched by a refresh started by `trigger` at
/// `now`. Unsubscribed feeds are never due.
#[must_use]
pub fn is_due(feed: &Feed, trigger: RefreshTrigger, now: OffsetDateTime) -> bool {
    if feed.unsubscribed_at.is_some() {
        return false;
    }
    let backing_off = feed.next_attempt_at.is_some_and(|next| now < next);
    match trigger {
        RefreshTrigger::OneFeed => true,
        RefreshTrigger::AllFeeds => !backing_off,
        RefreshTrigger::Automatic => {
            !backing_off
                && feed
                    .last_fetched_at
                    .is_none_or(|last| now - last >= AUTOMATIC_INTERVAL)
        }
    }
}

/// The earliest next attempt after `failures` failures in a row.
///
/// The last failure was at `attempt_at`; `failures` counts from 1. The wait
/// is `15 min × 2^(failures − 1)`, at most 24 hours, or the server's
/// `retry_after` when that is later, at most 7 days away.
#[must_use]
pub fn backoff_after(
    failures: u32,
    attempt_at: OffsetDateTime,
    retry_after: Option<OffsetDateTime>,
) -> OffsetDateTime {
    let doublings = failures.saturating_sub(1).min(16);
    let delay = BACKOFF_BASE
        .checked_mul(1_i32 << doublings)
        .map_or(BACKOFF_MAX, |d| d.min(BACKOFF_MAX));
    let backoff = attempt_at + delay;
    match retry_after {
        Some(server) if server > backoff => server.min(attempt_at + RETRY_AFTER_MAX),
        _ => backoff,
    }
}

/// Entries split by a first fetch: the ones to add, and the ones to record as
/// seen without adding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstFetchSplit<T> {
    /// Entries to add, newest first.
    pub keep: Vec<T>,
    /// Entries to skip now and later.
    pub skip: Vec<T>,
}

/// Split a first fetch's entries: dated entries come first, newest first, then
/// undated ones in document order; the first `limit` are kept.
#[must_use]
pub fn select_first_fetch<T>(
    entries: Vec<T>,
    limit: usize,
    published_at: impl Fn(&T) -> Option<OffsetDateTime>,
) -> FirstFetchSplit<T> {
    let (mut dated, undated): (Vec<T>, Vec<T>) =
        entries.into_iter().partition(|e| published_at(e).is_some());
    // Stable, so entries with the same date keep their document order.
    dated.sort_by_key(|e| std::cmp::Reverse(published_at(e)));
    let mut ordered = dated;
    ordered.extend(undated);
    let skip = if ordered.len() > limit {
        ordered.split_off(limit)
    } else {
        Vec::new()
    };
    FirstFetchSplit {
        keep: ordered,
        skip,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;
    use uuid::Uuid;

    const NOW: OffsetDateTime = datetime!(2027-01-01 12:00 UTC);

    fn feed() -> Feed {
        Feed {
            id: Uuid::nil(),
            title: "t".to_owned(),
            url: "https://example.com/feed".to_owned(),
            site_url: None,
            description: None,
            etag: None,
            last_modified_header: None,
            error_count: 0,
            last_error: None,
            last_fetched_at: None,
            last_successful_fetch_at: None,
            folder_id: None,
            created_at: NOW,
            updated_at: NOW,
            unsubscribed_at: None,
            next_attempt_at: None,
            needs_first_fetch: false,
        }
    }

    #[test]
    fn automatic_fetches_never_fetched_feed() {
        assert!(is_due(&feed(), RefreshTrigger::Automatic, NOW));
    }

    #[test]
    fn automatic_skips_feed_checked_within_15_minutes() {
        let mut f = feed();
        f.last_fetched_at = Some(NOW - Duration::minutes(14));
        assert!(!is_due(&f, RefreshTrigger::Automatic, NOW));
        f.last_fetched_at = Some(NOW - Duration::minutes(15));
        assert!(is_due(&f, RefreshTrigger::Automatic, NOW));
    }

    #[test]
    fn automatic_skips_feed_backing_off() {
        let mut f = feed();
        f.last_fetched_at = Some(NOW - Duration::hours(2));
        f.next_attempt_at = Some(NOW + Duration::minutes(1));
        assert!(!is_due(&f, RefreshTrigger::Automatic, NOW));
        f.next_attempt_at = Some(NOW);
        assert!(is_due(&f, RefreshTrigger::Automatic, NOW));
    }

    #[test]
    fn automatic_never_fetches_unsubscribed() {
        let mut f = feed();
        f.unsubscribed_at = Some(NOW - Duration::days(1));
        for trigger in [
            RefreshTrigger::Automatic,
            RefreshTrigger::AllFeeds,
            RefreshTrigger::OneFeed,
        ] {
            assert!(!is_due(&f, trigger, NOW), "{trigger:?}");
        }
    }

    #[test]
    fn all_feeds_ignores_recent_check_but_not_backoff() {
        let mut f = feed();
        f.last_fetched_at = Some(NOW - Duration::minutes(1));
        assert!(is_due(&f, RefreshTrigger::AllFeeds, NOW));
        f.next_attempt_at = Some(NOW + Duration::minutes(5));
        assert!(!is_due(&f, RefreshTrigger::AllFeeds, NOW));
    }

    #[test]
    fn one_feed_ignores_backoff() {
        let mut f = feed();
        f.last_fetched_at = Some(NOW - Duration::minutes(1));
        f.next_attempt_at = Some(NOW + Duration::hours(5));
        assert!(is_due(&f, RefreshTrigger::OneFeed, NOW));
    }

    #[test]
    fn backoff_doubles_to_24h() {
        let expected = [15, 30, 60, 120, 240, 480, 960, 1440, 1440];
        for (i, minutes) in expected.iter().enumerate() {
            let failures = u32::try_from(i + 1).unwrap_or(u32::MAX);
            assert_eq!(
                backoff_after(failures, NOW, None),
                NOW + Duration::minutes(*minutes),
                "failures = {failures}"
            );
        }
        assert_eq!(
            backoff_after(u32::MAX, NOW, None),
            NOW + Duration::hours(24)
        );
        assert_eq!(
            backoff_after(0, NOW, None),
            NOW + Duration::minutes(15),
            "0 is treated as the first failure"
        );
    }

    #[test]
    fn retry_after_wins_capped() {
        // Later than the backoff: the server's time wins.
        let later = NOW + Duration::hours(3);
        assert_eq!(backoff_after(1, NOW, Some(later)), later);
        // Sooner than the backoff: the backoff wins.
        let sooner = NOW + Duration::minutes(1);
        assert_eq!(
            backoff_after(1, NOW, Some(sooner)),
            NOW + Duration::minutes(15)
        );
        // Capped at 7 days.
        assert_eq!(
            backoff_after(1, NOW, Some(NOW + Duration::days(30))),
            NOW + Duration::days(7)
        );
    }

    type Named = (&'static str, Option<u8>);

    fn date(e: &Named) -> Option<OffsetDateTime> {
        e.1.map(|d| NOW + Duration::days(i64::from(d)))
    }

    fn names(v: &[Named]) -> Vec<&'static str> {
        v.iter().map(|e| e.0).collect()
    }

    #[test]
    fn first_fetch_orders_dated_then_undated() {
        // (name, day) with None for undated, in document order.
        let entries = vec![
            ("u1", None),
            ("d2", Some(2)),
            ("u2", None),
            ("d5", Some(5)),
            ("d1", Some(1)),
        ];
        let split = select_first_fetch(entries.clone(), 4, date);
        assert_eq!(names(&split.keep), ["d5", "d2", "d1", "u1"]);
        assert_eq!(names(&split.skip), ["u2"]);

        let all = select_first_fetch(entries, FIRST_FETCH_LIMIT, date);
        assert_eq!(all.keep.len(), 5);
        assert!(all.skip.is_empty());
    }
}
