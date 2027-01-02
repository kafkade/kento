# ADR-037: Feed Fetching in the App: Bounded Requests, Backoff, and Soft Unsubscribe

**Status**: Accepted
**Date**: 2027-01-01
**Deciders**: kafkade
**Amends**: None (applies ADR-034 D-05 and D-07 to feeds)

> Accepted with the plan for [spec 002](../../specs/002-feed-subscribe-refresh/spec.md)
> (R-03, R-04, #250). Detail is in that spec's
> [research](../../specs/002-feed-subscribe-refresh/research.md) and
> [data model](../../specs/002-feed-subscribe-refresh/data-model.md).

## Context

ADR-034 moves feed fetching into the app's Rust facade (`kento-uniffi`, D-05). It also makes
refresh foreground-first, with best-effort background refresh (D-07). The only fetching code
today is in the developer CLI. It has no limit on download size or redirects, and no backoff.
It fails a feed's refresh when an entry's link is already in the library. The app's facade
holds one database connection behind a mutex for every call. Unsubscribing deletes a feed's
item metadata, and with it the source label of every item the reader kept.

The accepted spec decides the user-facing rules:

- D1: a new subscription brings in the newest 20 entries.
- D2: unsubscribing keeps the items the reader acted on, with their label.
- D3: automatic refresh skips feeds checked in the last 15 minutes, and failures back off from
  15 minutes to 24 hours.
- D4: best-effort background refresh on iPhone.

This ADR records the lasting technical choices behind them. Sync (R-16) and the CLI inherit
them.

## Decision

1. **Every request is bounded.**
   - It has a 10-second limit to connect and a 30-second limit for the whole request.
   - A feed's body may be at most 10 MiB, and a page used for discovery at most 5 MiB.
   - At most 5 redirects are followed, and only to `http` or `https` addresses.
   - At most 6 requests run at once, and at most 2 to the same host.
   - No cookies are kept and no referrer is sent; the user agent is a generic kento one.
   - Addresses on private networks are allowed.
2. **The database is never held across the network.** A refresh has three steps:
   - plan: choose the due feeds, with the database lock held briefly;
   - fetch: download and parse, without the lock;
   - apply: one transaction per feed, writing its items and health together.

   The library keeps a generation counter that restore and undo increment. Results from an
   older generation are discarded. Only one refresh runs at a time, and it can be cancelled
   between feeds.
3. **Offline isn't a feed failure.** A run in which every attempted fetch failed to connect
   changes no feed's health. Automatic refreshes don't start when the system reports no
   network.
4. **Backoff is stored.** Each feed stores `next_attempt_at`, the time of its next automatic
   attempt. After failures it doubles from 15 minutes up to 24 hours. A server's
   `Retry-After` overrides it when later, capped at 7 days. A refresh of one feed the reader
   asks for ignores it.
5. **Unsubscribe is a soft delete.** `feeds.unsubscribed_at` hides the feed from lists, refresh,
   and OPML export. The row stays, so the items the reader kept keep their source label. The
   feed's untouched inbox items are removed in the same transaction. Subscribing again to the
   same address revives the row and applies D1 again.
6. **One item per link.** Entry links are canonicalised as shared pages' links are. An entry
   whose link is already in the library is skipped without failing the feed. The entries a
   first fetch leaves out under D1 are recorded in `feed_skipped_entries`, so later refreshes
   don't add them.

## Consequences

- Migration V18 adds three `feeds` columns and one table. Backups made after it need a build
  that knows schema 18; older backups restore with defaults. Release notes must say so.
- Sync (R-16) must carry `unsubscribed_at` as part of a subscription's state. A synced
  unsubscribe applies the D2 cleanup on each device.
- The developer CLI keeps its own fetch code until it's moved onto these rules. Until then it
  can still fail a refresh on a link collision.
- The limits are constants in `kento-uniffi`. Changing them is a code change, not a setting.

## Alternatives considered

- **Fetching in Swift with `URLSession`**: rejected by ADR-034 D-05, because fetching would
  then be split across two languages.
- **A second database connection for refresh**: it would work in WAL mode, but it weakens the
  single-owner rule for the database handle (N-08, ADR-035) for no gain once the lock is held
  only briefly.
- **A hard-delete unsubscribe with a copied source label on items**: duplicated data, and a
  table rebuild to change the foreign key.
- **Guessing feed paths during discovery**: extra requests the reader didn't ask for; discovery
  is limited to what the page advertises.
