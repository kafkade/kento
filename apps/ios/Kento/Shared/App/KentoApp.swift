import SwiftUI

/// The production kento app for iPhone and Mac. Each platform brings its own
/// `RootView` (`Kento/iOS`: tabs; `Kento/macOS`: a sidebar) over the shared
/// library, screens, and flows in `Kento/Shared`.
///
/// Content is served entirely by the Rust `kento-core` library through the
/// KentoKit wrapper (UniFFI bindings) — the Swift side only renders it, with
/// no hand-written FFI glue (ADR-019). The app owns a single `AppEnvironment`
/// (the composition root / DI container) and injects it into the view tree.
@main
struct KentoApp: App {
    /// Opens the library once at launch (R-01, R-02). Only an open library gets
    /// an `AppEnvironment`, the single DI container the views share.
    @StateObject private var bootstrap = LibraryBootstrap()

    var body: some Scene {
        WindowGroup {
            switch bootstrap.state {
            case let .ready(environment):
                LibraryRoot(environment: environment)
            case let .failed(failure):
                LibraryUnavailableView(failure: failure, onRetry: bootstrap.retry)
            }
        }
        #if os(macOS)
        .defaultSize(width: 1100, height: 720)
        #endif
        // Each platform brings its own: the Mac's Refresh Feeds command (⌘R),
        // and the iPhone's background feed refresh (spec 002, D4).
        .kentoCommands(bootstrap: bootstrap)
        .kentoFeedBackgroundTasks(bootstrap: bootstrap)
        #if os(macOS)
        Settings {
            SettingsWindow(bootstrap: bootstrap)
        }
        #endif
    }
}

/// The app over an open library. Share captures are drained only here, so they
/// are never ingested or deleted without a durable library (ADR-034 D-12).
private struct LibraryRoot: View {
    @ObservedObject var environment: AppEnvironment

    /// Drives share-extension finalization: we drain the staging drop folder
    /// whenever the app becomes active (ADR-021's scan-on-open baseline).
    @Environment(\.scenePhase) private var scenePhase

    var body: some View {
        RootView()
            .environmentObject(environment)
            .environmentObject(environment.feeds)
            .task {
                // Launch drain: pick up anything staged while we were gone.
                environment.finalizePendingCaptures()
                // Then check the feeds that are due (spec 002, FR-008).
                environment.feeds.refreshAutomatically()
            }
            .onChange(of: scenePhase) { oldPhase, phase in
                // Foreground drain: a capture shared while the app was
                // backgrounded lands the next time the user opens it.
                if phase == .active {
                    environment.finalizePendingCaptures()
                    environment.feeds.refreshAutomatically()
                } else if oldPhase == .active {
                    // Leaving the foreground stops a refresh; feeds already
                    // done are kept (FR-017).
                    environment.feeds.cancel()
                }
                if phase == .background {
                    BackgroundRefresh.schedule()
                }
            }
    }
}
