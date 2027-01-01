//! Backup files for the app's UI checks (spec 001 quickstart §4, #276).
//!
//! `scripts/ui-checks.sh` runs this ignored test with `KENTO_UI_FIXTURES_DIR`
//! set, then copies the files into the Simulator's Files app, where
//! `KentoUITests` picks them in the restore flow. The files come from the same
//! fixtures the restore tests use, so the app and the Rust tests check the
//! same archives. The protected backup's passphrase is `common::PASSPHRASE`.

mod common;

use common::{backup_file, bad_archives, empty_backup, protected_backup_file, seed_file};

#[test]
#[ignore = "writes fixtures for scripts/ui-checks.sh"]
fn write_ui_fixtures() {
    let Some(out) = std::env::var_os("KENTO_UI_FIXTURES_DIR") else {
        panic!("set KENTO_UI_FIXTURES_DIR to the output directory");
    };
    let out = std::path::PathBuf::from(out);
    std::fs::create_dir_all(&out).unwrap();
    let work = common::TempDir::new("ui-fixtures");

    // "Owner post" (inbox), "Owner bookmark" (later), a highlight, a note, tags,
    // collections, a feed in a folder, a rule, and review cards with logs.
    let db = work.file("owner.db");
    seed_file(&db, "Owner");
    let plain = out.join("kento-owner.zip");
    backup_file(&db, &plain);
    protected_backup_file(&db, &out.join("kento-owner-protected.kentobackup"));

    std::fs::copy(empty_backup(work.path()), out.join("kento-empty.zip")).unwrap();

    for (label, path) in bad_archives(&plain, work.path()) {
        let name = match label {
            "not_a_backup" => "refused-not-a-backup.zip",
            "foreign_zip" => "refused-foreign.zip",
            "truncated" => "refused-truncated.zip",
            "missing_entry" => "refused-missing-entry.zip",
            "newer" => "refused-newer-version.zip",
            other => panic!("unexpected fixture {other}"),
        };
        std::fs::copy(path, out.join(name)).unwrap();
    }
}
