# Data model: Subscribe to feeds and refresh them on iPhone and Mac

Phase 1 for [plan.md](plan.md). Rationale for each choice: [research.md](research.md).

## Migration V18: `V18__feed_subscriptions.sql`

A forward-only migration in `crates/kento-storage/migrations/`, following V1–V17. It adds
columns and a table and keeps every existing row.

```sql
-- Soft unsubscribe (D2, research R8): the row, its title, and its items' metadata stay so kept
-- items keep their source label. NULL = subscribed.
ALTER TABLE feeds ADD COLUMN unsubscribed_at TEXT;

-- Earliest time an automatic or all-feeds refresh may try this feed again (research R5).
-- NULL = no backoff.
ALTER TABLE feeds ADD COLUMN next_attempt_at TEXT;

-- TRUE until the feed's first successful fetch after (re)subscribing, when D1's newest-20
-- rule applies (research R6).
ALTER TABLE feeds ADD COLUMN needs_first_fetch INTEGER NOT NULL DEFAULT 0;

CREATE INDEX idx_feeds_active ON feeds(unsubscribed_at, next_attempt_at);

-- Entries a first fetch skipped under D1, so later refreshes treat them as seen (R6).
CREATE TABLE feed_skipped_entries (
    feed_id   TEXT NOT NULL REFERENCES feeds(id) ON DELETE CASCADE,
    entry_key TEXT NOT NULL,
    PRIMARY KEY (feed_id, entry_key)
) WITHOUT ROWID;
```

Existing feeds start as subscribed (`unsubscribed_at` NULL), with no backoff and
`needs_first_fetch = 0`: they were fetched before, so D1 doesn't apply to them.

## Entities

### Feed (subscription): table `feeds`, `kento_core::model::Feed`

| Field | Type | Notes |
| --- | --- | --- |
| `id` | UUID | unchanged |
| `title`, `url`, `site_url`, `description` | text | `url` stays `UNIQUE`; a permanent redirect chain on refresh updates `url` unless another row has it |
| `etag`, `last_modified_header` | text? | validators for conditional GET (FR-010); cleared on resubscribe |
| `error_count` | int | failures in a row; 0 after a success |
| `last_error` | text? | the last error in plain words (see [Failure reasons](#failure-reasons)) |
| `last_fetched_at` | time? | last attempt, successful or not; drives the 15-minute automatic rule (D3) |
| `last_successful_fetch_at` | time? | shown as "updated …" (FR-015); the column exists since V2, and the model gains the field (T005) |
| `folder_id` | UUID? | unchanged (FR-007) |
| `unsubscribed_at` | time? | **new**; set by unsubscribe, cleared by resubscribe |
| `next_attempt_at` | time? | **new**; backoff or `Retry-After`; cleared by a success |
| `needs_first_fetch` | bool | **new**; set on subscribe and resubscribe, cleared by the first successful fetch |

The new struct fields take `#[serde(default)]`, so backups made before V18 restore with the
defaults. A backup made after V18 carries `schema_version` 18, which an older build refuses
as newer (`crates/kento-storage/src/backup.rs:431`). That is the existing rule; the release
notes must mention it.

**States.**

```text
            subscribe (new row, needs_first_fetch)
                    │
                    ▼
   ┌────────── subscribed ◄──────── resubscribe (clear unsubscribed_at, validators;
   │   refresh: ok → error_count 0, next_attempt_at NULL      set needs_first_fetch)
   │   refresh: failure → error_count+1, next_attempt_at = backoff
   │                │                              ▲
   │           unsubscribe                          │
   │                ▼                               │
   └────────► unsubscribed ─────────────────────────┘
               (kept items keep the label; never refreshed; hidden from lists and OPML)
```

**Health shown to the reader** (derived; not stored):

| Health | Rule |
| --- | --- |
| `NeverUpdated` | `last_successful_fetch_at` is NULL and `error_count` = 0 |
| `Ok` | `error_count` = 0 |
| `Failing` | `error_count` ≥ 1, with `last_error` and `next_attempt_at` |

### Feed folder: table `feed_folders`

Unchanged. The app lists folders and shows each active feed under its `folder_id`. Nested
folders are shown nested, and empty folders are hidden.

### Feed item: tables `content_items` and `feed_item_meta`

Unchanged in shape. A new item from a feed is created as follows:

- `content_type` is `feed_item`, `status` is `inbox`, and `read_at` is NULL;
- `url` is the entry's canonical link (research R7);
- `title` is the entry's title, or its link when the entry has none;
- `content_text` and `excerpt` come from the feed;
- `published_at` is the entry's date;
- `feed_item_meta` gets the feed's id, the GUID, and the summary.

**Entry key** (dedupe): the entry's GUID when present, otherwise its canonical link. An entry
with neither is **dropped**: nothing could stop it from being added twice.

- **A reused GUID** (a new entry carrying the GUID of one already seen) counts as seen and adds
  nothing. A feed that does this loses that entry; kento can't tell it apart from an edit.
- **Changed GUIDs** (a feed that reissues every entry with new GUIDs) add nothing for entries
  whose canonical links are already in the library, under the one-item-per-link rule
  (research R7). Entries without links would be added again; that is accepted.

### Skipped entry: table `feed_skipped_entries`

| Field | Notes |
| --- | --- |
| `feed_id` | the feed; cascades on a hard delete (restore replaces whole tables) |
| `entry_key` | as above |

It is written only by a first fetch, for entries beyond the newest 20. It's included in the
backup as a new entry, `feed_skipped_entries.json`, which is optional when reading, so older
backups restore without it.

### Refresh run (not stored)

This is the in-memory report returned to the app; see
[contracts/ffi-feeds.md](contracts/ffi-feeds.md) `FeedRefreshReport`.

## Rules (pure, in `kento-core`)

- **`is_due(feed, trigger, now)`**: see research R5. Unsubscribed feeds are never due.
- **`backoff_after(failures, attempt_at, retry_after)`**: `attempt_at + min(15 min ×
  2^(failures − 1), 24 h)`, or `retry_after` when that is later, capped at `attempt_at + 7
  days`.
- **`select_first_fetch(entries, limit = 20)`**: this splits the entries into *keep* and
  *skip*. Dated entries come first, newest first; undated entries follow in document order.
  The first `limit` are kept.

## Unsubscribe (D2), as one transaction

1. Check that the feed exists and is subscribed. If it is already unsubscribed, the call
   succeeds with 0 removed.
2. Delete the feed's **untouched** items. These are the `content_items` joined through
   `feed_item_meta.feed_id` that meet every one of these conditions:
   - `status = 'inbox'` and `read_at IS NULL`;
   - the item is not the `source_item_id` of any `highlight_meta` row;
   - it has no `notes` row;
   - it has no `content_item_tags` row;
   - it has no `content_item_collections` row.

   Their `feed_item_meta` rows cascade.
3. Set `unsubscribed_at = now`, and clear `next_attempt_at`.
4. Return the number of items removed and kept.

## Apply a fetch result, as one transaction per feed

The input is a prepared outcome: either a success with entries that are already parsed and
canonicalised, plus the new validators and an optional new URL, or a failure with its reason
and an optional `Retry-After`.

1. If the library's generation changed, or the feed is gone or unsubscribed, do nothing
   (research R10).
2. **Success:**
   - If `needs_first_fetch` is set, split the entries with `select_first_fetch` and insert the
     *skip* keys into `feed_skipped_entries`.
   - For each entry that is kept or new: skip it when its key is seen (in the item metadata or
     the skipped entries) or its link belongs to any item. Otherwise insert the item and its
     metadata.
   - Update the validators; set `error_count` to 0; clear `last_error` and `next_attempt_at`;
     set `last_fetched_at` and `last_successful_fetch_at` to now; clear `needs_first_fetch`;
     update `url` if it was permanently redirected.
3. **Not modified (304):** as a success with no entries. The validators are kept, and
   `needs_first_fetch` stays set if it was set.
4. **Failure** (not an offline run): `error_count + 1`, `last_error`, `last_fetched_at = now`,
   and `next_attempt_at = backoff_after(…)`.
5. **Offline run** (research R4): nothing is written to any feed, not even `last_fetched_at`, so
   the next refresh with a connection tries them again.

## Failure reasons

These are the plain words stored in `last_error` and shown in the feed list. No item content
is stored, only the address's host and a status code.

| Kind | Text |
| --- | --- |
| Offline (in a mixed run) | "Couldn't connect to {host}." |
| TimedOut | "{host} took too long to answer." |
| Http(404/410) | "{host} says this feed no longer exists ({status})." |
| Http(429/503) | "{host} asked kento to slow down; trying again later." |
| Http(other) | "{host} answered with an error ({status})." |
| TooLarge | "The feed is larger than kento accepts (10 MB)." |
| NotAFeed | "This address isn't a feed any more." |
| TooManyRedirects | "{host} redirects too many times." |
| BadAddress | "The feed address isn't a web address kento can fetch." |
