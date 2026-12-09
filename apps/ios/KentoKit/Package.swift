// swift-tools-version: 5.9
import PackageDescription

// KentoKit — the idiomatic Swift wrapper over the UniFFI-generated bindings
// for `kento-core` (ADR-019). The app imports only `KentoKit` and never
// touches the generated FFI symbols directly.
//
// The binary artifacts this package depends on are produced by
// `scripts/build-ios.sh` and are git-ignored:
//   - Frameworks/KentoFFI.xcframework          (Rust static-lib slices)
//   - Sources/KentoBindings/kento_uniffi.swift (generated bindings)
// Run `./scripts/build-ios.sh` before `swift build` / `swift test`.
let package = Package(
    name: "KentoKit",
    // Platform floor: iOS 26 / macOS 26 (ADR-034 D-14). Keep in sync with
    // apps/ios/project.yml, scripts/build-ios.sh, and .github/workflows/ios.yml.
    platforms: [
        .iOS("26.0"),
        // macOS is supported so `swift test` runs natively on the host (a fast
        // inner loop with no Simulator); the XCFramework ships a macOS slice.
        .macOS("26.0"),
    ],
    products: [
        .library(name: "KentoKit", targets: ["KentoKit"]),
    ],
    targets: [
        // The Rust core, compiled to static libraries and packaged as an
        // XCFramework (iOS device + simulator + macOS host slices).
        .binaryTarget(
            name: "KentoFFI",
            path: "Frameworks/KentoFFI.xcframework"
        ),
        // The UniFFI-generated Swift bindings. Pure generated code — do not edit.
        .target(
            name: "KentoBindings",
            dependencies: ["KentoFFI"]
        ),
        // The idiomatic wrapper the app consumes.
        .target(
            name: "KentoKit",
            dependencies: ["KentoBindings"]
        ),
        .testTarget(
            name: "KentoKitTests",
            dependencies: ["KentoKit"]
        ),
    ]
)
