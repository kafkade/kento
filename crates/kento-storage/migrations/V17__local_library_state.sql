-- Local-only state of this database file (ADR-035). Never synced (not a sync
-- entity class) and never written to backups (not in the archive's table list).
--
-- restore_id        the restore that produced this library; NULL if never restored
-- kept_for_restore  set only in a kept previous copy: the restore that replaced it
-- replaced_at       set only in a kept previous copy: when it was replaced (RFC 3339)
CREATE TABLE local_library_state (
    id               INTEGER PRIMARY KEY CHECK (id = 1),
    restore_id       TEXT,
    kept_for_restore TEXT,
    replaced_at      TEXT
);

INSERT INTO local_library_state (id) VALUES (1);
