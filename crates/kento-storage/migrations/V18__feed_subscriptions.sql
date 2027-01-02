-- Feed subscribe and refresh in the app (spec 002, ADR-037).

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
