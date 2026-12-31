#!/usr/bin/env bash
#
# Runs the app's UI checks (apps/ios/KentoUITests) on an iPhone Simulator.
#
# The checks cover the library safety rules (#247) and the backup, restore,
# undo, and export flows of spec 001 (quickstart §4, #276). They pick backup
# files from the Files app, so this script first writes those files with the
# Rust fixtures (crates/kento-uniffi/tests/ui_fixtures.rs) and copies them into
# the Simulator's On My iPhone › kento-ui-fixtures.
#
#   ./scripts/build-ios.sh                    # once, and after kento-uniffi changes
#   ./scripts/ui-checks.sh                    # every check
#   ./scripts/ui-checks.sh LibrarySafetyUITests
#   KENTO_SIMULATOR=<udid or name> ./scripts/ui-checks.sh
#
# The default simulator is named "kento restore checks" (create one with
# `xcrun simctl create "kento restore checks" "iPhone 17"` on an iOS 26 runtime).
# Use a simulator no other project is testing on: concurrent UI test runs share
# testmanagerd and interrupt each other. Don't use the keyboard or mouse on the
# Simulator while it runs. Results: $KENTO_UI_RESULTS (default
# $TMPDIR/kento-ui-checks.xcresult).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

SIMULATOR="${KENTO_SIMULATOR:-kento restore checks}"
RESULTS="${KENTO_UI_RESULTS:-${TMPDIR:-/tmp}/kento-ui-checks.xcresult}"
FIXTURES="$(mktemp -d)"
trap 'rm -rf "$FIXTURES"' EXIT

if pgrep -fl "xcodebuild.* test" >/dev/null; then
  echo "warning: another xcodebuild test run is active; UI tests may interrupt each other" >&2
fi

UDID="$(xcrun simctl list devices available -j | python3 -c '
import json, sys
want = sys.argv[1]
for runtime, devices in json.load(sys.stdin)["devices"].items():
    for d in devices:
        if want in (d["udid"], d["name"]):
            print(d["udid"]); sys.exit()
sys.exit("no available simulator named or with udid: " + want)
' "$SIMULATOR")"

echo "==> Writing backup fixtures"
KENTO_UI_FIXTURES_DIR="$FIXTURES" cargo test -q -p kento-uniffi --all-features \
  --test ui_fixtures -- --ignored >/dev/null

echo "==> Copying them into Files on $SIMULATOR ($UDID)"
xcrun simctl boot "$UDID" 2>/dev/null || true
xcrun simctl bootstatus "$UDID" -b >/dev/null
GROUPS_DIR="$HOME/Library/Developer/CoreSimulator/Devices/$UDID/data/Containers/Shared/AppGroup"
LOCAL=""
for dir in "$GROUPS_DIR"/*/; do
  id="$(plutil -extract MCMMetadataIdentifier raw \
    "$dir/.com.apple.mobile_container_manager.metadata.plist" 2>/dev/null || true)"
  if [[ "$id" == "group.com.apple.FileProvider.LocalStorage" ]]; then
    LOCAL="$dir/File Provider Storage"
  fi
done
if [[ -z "$LOCAL" ]]; then
  echo "error: no On My iPhone storage on $UDID; open the Files app on it once" >&2
  exit 1
fi
mkdir -p "$LOCAL"
rm -rf "$LOCAL/kento-ui-fixtures"
# Exports the checks save land at the top of On My iPhone; backups in the fixture folder.
rm -f "$LOCAL"/kento-backup-* "$LOCAL"/kento-*.opml "$LOCAL"/kento-*.json
cp -R "$FIXTURES" "$LOCAL/kento-ui-fixtures"

echo "==> Generating the Xcode project"
(cd apps/ios && xcodegen generate --quiet)

ONLY=()
for test in "$@"; do ONLY+=("-only-testing:KentoUITests/$test"); done

echo "==> Running the UI checks"
rm -rf "$RESULTS"
cd apps/ios
xcodebuild test \
  -project Kento.xcodeproj \
  -scheme Kento \
  -destination "id=$UDID" \
  -resultBundlePath "$RESULTS" \
  ${ONLY[@]+"${ONLY[@]}"}
echo "==> Results and screenshots: $RESULTS"
