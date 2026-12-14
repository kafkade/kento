//! Guard: every table is either replaced by a restore/undo or explicitly left
//! alone (data-model.md "Table lists", ADR-035). A migration that adds a table
//! must put it on one list, or restores would silently skip it.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;

use kento_storage::Database;
use kento_storage::restore::{NEVER_TOUCHED, REPLACED_TABLES};

#[test]
fn every_table_is_on_exactly_one_list() {
    let dir = std::env::temp_dir().join(format!("kento-restore-tables-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("kento.db");
    drop(Database::open(&path).unwrap());

    let conn = rusqlite::Connection::open(&path).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table'
             AND name NOT LIKE 'sqlite_%' AND name NOT LIKE 'content_items_fts_%'",
        )
        .unwrap();
    let tables: BTreeSet<String> = stmt
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();

    let replaced: BTreeSet<String> = REPLACED_TABLES.iter().map(|s| (*s).to_owned()).collect();
    let untouched: BTreeSet<String> = NEVER_TOUCHED.iter().map(|s| (*s).to_owned()).collect();

    assert!(replaced.is_disjoint(&untouched), "a table is on both lists");
    let listed: BTreeSet<String> = replaced.union(&untouched).cloned().collect();
    let missing: Vec<_> = tables.difference(&listed).collect();
    let stale: Vec<_> = listed.difference(&tables).collect();
    assert!(missing.is_empty(), "tables on no list: {missing:?}");
    assert!(
        stale.is_empty(),
        "listed tables that don't exist: {stale:?}"
    );

    drop(stmt);
    drop(conn);
    let _ = std::fs::remove_dir_all(dir);
}
