# Quickstart: validating safe restore and backup

How to show the feature works end to end. Test names are the ones the tasks will create;
the exact pass/fail record goes in the Verification table in [plan.md](plan.md).

## Prerequisites

- Rust toolchain from `rust-toolchain.toml`; Xcode 26 with XcodeGen.
- `./scripts/build-ios.sh` has been run after any change to `kento-uniffi`, so `KentoKit`'s
  bindings are current.
- For device checks: a signed build on iPhone and Mac (needs #248).

## 1. Core safety (Rust, runs in CI)

```sh
cargo test -p kento-storage --all-features backup          # typed refusals, highlights count
cargo test -p kento-storage --all-features local_library_state
cargo test -p kento-uniffi --all-features --test restore_safety
cargo test -p kento-uniffi --all-features --test restore_faults
cargo test -p kento-uniffi --all-features --test restore_undo
cargo test -p kento-uniffi --all-features --test backup_roundtrip
cargo test -p kento-uniffi --all-features --test export_formats
```

Expected: all pass. `restore_faults` re-runs itself once per interruption stage (R14) and
asserts that, after reopening, the library equals either the original or the backup, record
for record, with no files left in `restore-staging/`.

## 2. Scale (manual, release build)

```sh
cargo test -p kento-uniffi --release --all-features --test restore_scale -- --ignored --nocapture
```

Generates a library with 20,000 items, 500 feeds, and 5,000 highlights, then backs it up
(plain and protected), prepares, commits with undo, and undoes. It prints the time and peak
memory of each step. Record the numbers in the plan. The on-device check of SC-003 is
separate (section 4).

## 3. Bindings and app build (macOS host)

```sh
./scripts/build-ios.sh
(cd apps/ios/KentoKit && swift test)
./scripts/smoke-macos.sh
(cd apps/ios && xcodegen generate)
cd apps/ios && xcodebuild -project Kento.xcodeproj -scheme Kento \
  -destination 'generic/platform=iOS Simulator' -configuration Debug \
  CODE_SIGNING_ALLOWED=NO build
```

Expected: tests pass; the app builds.

## 4. Manual app checks (iPhone Simulator now; signed iPhone and Mac after #248)

Use a library with a few items, highlights, and feeds. Follow
[contracts/backup-ui.md](contracts/backup-ui.md).

1. **Back up, plain**: Back Up Library → no passphrase → save to Files. A dated ZIP appears.
2. **Back up, protected**: with a passphrase. Restoring it asks for the passphrase; a wrong
   one is refused and the library is unchanged.
3. **Refusals**: restore a non-kento ZIP, a truncated backup, and a backup whose manifest
   has a higher `schema_version`. Each shows its message; the library is unchanged.
3a. **iCloud Drive file**: restore a backup stored in iCloud Drive that isn't downloaded on
   this device. It downloads, then the preview appears; with the network off, the `Io`
   message appears and the library is unchanged.
4. **Restore with undo**: add an item, restore the earlier backup, check the preview counts,
   confirm. The item is gone. Undo Last Restore → the item is back; Undo disappears.
5. **Interrupted restore**: confirm a restore and immediately stop the app from Xcode. On
   relaunch the library is the old one or the restored one, never empty.
6. **Captures during restore**: share a page from Safari while the preview is showing, then
   confirm. After the restore the page appears once.
7. **Accessibility**: repeat 1, 2, and 4 with VoiceOver and the largest Dynamic Type size.
8. **Clean device (J11)**: on a fresh install in airplane mode, restore a backup of the
   owner's library. Items, highlights, notes, tags, collections, feeds, and review state are
   present.
9. **Mac**: repeat 1–4 on the Mac app (blocked until #248).
