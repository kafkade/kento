//! Interruption safety (spec FR-002, FR-003, FR-017, SC-001, SC-006; research
//! R14). Each case re-runs this test binary as a child process that aborts at
//! a named stage (`KENTO_FAULT_AT`, feature `fault-injection`), then reopens
//! the library and checks it is exactly one of the allowed outcomes, with no
//! leftover working files.

#![cfg(feature = "fault-injection")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::Path;
use std::process::Command;

use common::{
    Dump, TempDir, backup_file, dump, dump_records, path_string, seed_file, staging_files,
};
use kento_uniffi::Library;

const SCENARIO: &str = "KENTO_FAULT_SCENARIO";
const DIR: &str = "KENTO_FAULT_DIR";

/// Entry point for the child process; a no-op in a normal test run.
#[test]
fn fault_child() {
    let Ok(scenario) = std::env::var(SCENARIO) else {
        return;
    };
    let dir = std::path::PathBuf::from(std::env::var(DIR).unwrap());
    let lib = Library::open(path_string(&dir.join("kento.db"))).unwrap();
    let archive = path_string(&dir.join("b.zip"));
    match scenario.as_str() {
        "restore" => {
            lib.prepare_restore(archive, None)
                .unwrap()
                .commit(false)
                .unwrap();
        }
        "restore_keep" => {
            lib.prepare_restore(archive, None)
                .unwrap()
                .commit(true)
                .unwrap();
        }
        "undo" => {
            lib.undo_last_restore().unwrap();
        }
        other => panic!("unknown scenario {other}"),
    }
}

/// Run `scenario` in a child that aborts at `stage`; assert it really aborted.
fn run_child(dir: &Path, scenario: &str, stage: &str) {
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "fault_child", "--nocapture", "--test-threads=1"])
        .env(SCENARIO, scenario)
        .env(DIR, dir)
        .env("KENTO_FAULT_AT", stage)
        .status()
        .unwrap();
    // A panic exits with code 101 and a missed stage with 0; only an abort at
    // the stage passes.
    assert!(
        aborted(status),
        "{scenario}: the child exited with {status} instead of aborting at {stage}"
    );
}

/// `true` if the child ended through `std::process::abort()`: SIGABRT on Unix,
/// the fast-fail status `STATUS_STACK_BUFFER_OVERRUN` (0xC0000409) on Windows,
/// where there are no signals.
#[cfg(unix)]
fn aborted(status: std::process::ExitStatus) -> bool {
    use std::os::unix::process::ExitStatusExt;
    const SIGABRT: i32 = 6;
    status.signal() == Some(SIGABRT)
}

#[cfg(windows)]
fn aborted(status: std::process::ExitStatus) -> bool {
    #[allow(clippy::cast_possible_wrap)]
    const STATUS_STACK_BUFFER_OVERRUN: i32 = 0xC000_0409_u32 as i32;
    status.code() == Some(STATUS_STACK_BUFFER_OVERRUN)
}

/// Library A at `dir/kento.db` and a backup of library B at `dir/b.zip`.
/// Returns the record dumps of A and B.
fn setup(dir: &TempDir) -> (Dump, Dump) {
    seed_file(&dir.db(), "A");
    let b = dir.file("source-b.db");
    seed_file(&b, "B");
    backup_file(&b, &dir.file("b.zip"));
    (dump_records(&dir.db()), dump_records(&b))
}

/// Reopen the library as the app would after a crash, then return its dump.
fn reopen(dir: &TempDir) -> Dump {
    let lib = Library::open(path_string(&dir.db())).unwrap();
    drop(lib);
    assert!(
        staging_files(dir.path()).is_empty(),
        "staging files survived recovery"
    );
    dump_records(&dir.db())
}

#[test]
fn killed_after_staging_keeps_original() {
    let dir = TempDir::new("fault-stage");
    let (a, _) = setup(&dir);
    let full_before = dump(&dir.db());
    run_child(dir.path(), "restore", "stage:done");
    assert_eq!(reopen(&dir), a);
    assert_eq!(dump(&dir.db()), full_before);
}

#[test]
fn killed_inside_replace_keeps_original() {
    let dir = TempDir::new("fault-replace");
    let (a, _) = setup(&dir);
    let full_before = dump(&dir.db());
    run_child(dir.path(), "restore", "replace:after-delete");
    assert_eq!(reopen(&dir), a);
    assert_eq!(dump(&dir.db()), full_before);
}

#[test]
fn killed_after_commit_keeps_restore() {
    let dir = TempDir::new("fault-commit");
    let (_, b) = setup(&dir);
    run_child(dir.path(), "restore", "replace:after-commit");
    assert_eq!(reopen(&dir), b);
}

// ---- Undo (US5) -------------------------------------------------------------

fn previous_files(dir: &TempDir) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir.path().join("previous"))
        .map(|rd| {
            rd.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|n| {
                    std::path::Path::new(n)
                        .extension()
                        .is_some_and(|e| e == "db")
                })
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// Restore B over A with a kept copy, in this process.
fn restore_keeping_previous(dir: &TempDir) {
    let lib = Library::open(path_string(&dir.db())).unwrap();
    lib.prepare_restore(path_string(&dir.file("b.zip")), None)
        .unwrap()
        .commit(true)
        .unwrap();
}

#[test]
fn killed_while_copying_previous_keeps_original() {
    let dir = TempDir::new("fault-previous");
    let (a, _) = setup(&dir);
    run_child(dir.path(), "restore_keep", "previous:after-copy");
    assert_eq!(reopen(&dir), a);
    assert!(
        previous_files(&dir).is_empty(),
        "{:?}",
        previous_files(&dir)
    );
    let lib = Library::open(path_string(&dir.db())).unwrap();
    assert!(lib.previous_library().is_none());
}

#[test]
fn killed_after_commit_promotes_previous() {
    let dir = TempDir::new("fault-promote");
    let (a, b) = setup(&dir);
    run_child(dir.path(), "restore_keep", "replace:after-commit");
    assert_eq!(reopen(&dir), b);
    assert_eq!(previous_files(&dir), vec!["kento.previous.db".to_owned()]);
    let lib = Library::open(path_string(&dir.db())).unwrap();
    assert!(lib.previous_library().is_some());
    lib.undo_last_restore().unwrap();
    drop(lib);
    assert_eq!(dump_records(&dir.db()), a);
}

#[test]
fn killed_inside_undo_keeps_restore_and_undo() {
    let dir = TempDir::new("fault-undo");
    let (_, b) = setup(&dir);
    restore_keeping_previous(&dir);
    run_child(dir.path(), "undo", "undo:after-delete");
    assert_eq!(reopen(&dir), b);
    let lib = Library::open(path_string(&dir.db())).unwrap();
    assert!(
        lib.previous_library().is_some(),
        "undo must still be offered"
    );
}

#[test]
fn killed_after_undo_commit_finishes_undo() {
    let dir = TempDir::new("fault-undo-commit");
    let (a, _) = setup(&dir);
    restore_keeping_previous(&dir);
    run_child(dir.path(), "undo", "undo:after-commit");
    assert_eq!(reopen(&dir), a);
    assert!(
        previous_files(&dir).is_empty(),
        "{:?}",
        previous_files(&dir)
    );
    let lib = Library::open(path_string(&dir.db())).unwrap();
    assert!(lib.previous_library().is_none());
}
