#!/usr/bin/env bash
#
# Build the kento-uniffi Rust facade and package it as an XCFramework that the
# KentoKit Swift package (apps/ios/KentoKit) — and, through it, the SwiftUI
# app (apps/ios) — consumes with no hand-written FFI glue.
#
# Steps:
#   1. ensure the iOS device + simulator + macOS host Rust targets are installed,
#   2. build release static libraries for each,
#   3. generate the Swift bindings + C module headers with uniffi-bindgen,
#   4. assemble KentoFFI.xcframework (device + simulator + macOS slices),
#   5. drop the generated Swift into the package's bindings target.
#
# The macOS slice lets `swift test` run KentoKit natively on the host (a fast
# inner loop, no Simulator); the iOS/simulator slices are what the app links.
#
# Outputs (all git-ignored, regenerated on demand):
#   apps/ios/KentoKit/Frameworks/KentoFFI.xcframework
#   apps/ios/KentoKit/Sources/KentoBindings/kento_uniffi.swift
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

CRATE="kento-uniffi"
LIB="libkento_uniffi.a"
# deny.toml's [graph] checks the licences of these targets; keep the two in step.
IOS_TARGET="aarch64-apple-ios"
SIM_TARGET="aarch64-apple-ios-sim"
MAC_TARGET="aarch64-apple-darwin"
APP_DIR="apps/ios"
PKG_DIR="$APP_DIR/KentoKit"
GEN_DIR="$PKG_DIR/Sources/KentoBindings"
XCF="$PKG_DIR/Frameworks/KentoFFI.xcframework"

# Platform floor: iOS 26 / macOS 26 (ADR-034 D-14). Keep in sync with
# apps/ios/project.yml, apps/ios/KentoKit/Package.swift, and .github/workflows/ci.yml.
export IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-26.0}"
# MACOSX_DEPLOYMENT_TARGET is deliberately not exported: it also applies to host
# proc-macros, which the pinned toolchain then cannot load on newer macOS hosts.
# The macOS slice instead passes the floor to the C compiler only (bundled C code
# would otherwise target the host's macOS version); its Rust objects keep rustc's
# older default minimum, which links fine into the macOS 26 package.
MACOS_MIN="26.0"

echo "==> Ensuring Rust targets are installed"
rustup target add "$IOS_TARGET" "$SIM_TARGET" "$MAC_TARGET"

echo "==> Building static libraries (release)"
cargo build -p "$CRATE" --release --target "$IOS_TARGET"
cargo build -p "$CRATE" --release --target "$SIM_TARGET"
CFLAGS_aarch64_apple_darwin="-mmacosx-version-min=$MACOS_MIN" \
  cargo build -p "$CRATE" --release --target "$MAC_TARGET"

echo "==> Generating Swift bindings"
BIND="$(mktemp -d)"
HEADERS="$(mktemp -d)"
trap 'rm -rf "$BIND" "$HEADERS"' EXIT
cargo run -q --bin uniffi-bindgen -- generate \
  --library "target/$IOS_TARGET/release/$LIB" \
  --language swift --out-dir "$BIND"

echo "==> Staging generated Swift into the KentoBindings target"
mkdir -p "$GEN_DIR"
rm -f "$GEN_DIR"/*.swift
cp "$BIND/kento_uniffi.swift" "$GEN_DIR/"

cp "$BIND/kento_uniffiFFI.h" "$HEADERS/"
# An XCFramework's Clang module must be named module.modulemap.
cp "$BIND/kento_uniffiFFI.modulemap" "$HEADERS/module.modulemap"

echo "==> Assembling XCFramework (iOS device + simulator + macOS host)"
mkdir -p "$PKG_DIR/Frameworks"
rm -rf "$XCF"
xcodebuild -create-xcframework \
  -library "target/$IOS_TARGET/release/$LIB" -headers "$HEADERS" \
  -library "target/$SIM_TARGET/release/$LIB" -headers "$HEADERS" \
  -library "target/$MAC_TARGET/release/$LIB" -headers "$HEADERS" \
  -output "$XCF"

echo "==> Done"
echo "  XCFramework: $XCF"
echo "  Bindings:    $GEN_DIR/kento_uniffi.swift"
du -sh "$XCF" 2>/dev/null || true
