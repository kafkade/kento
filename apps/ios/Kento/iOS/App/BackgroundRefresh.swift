import BackgroundTasks
import SwiftUI

/// iPhone background feed refresh (spec 002, D4; research R12). Best effort:
/// iOS decides when, or whether, the task runs.
enum BackgroundRefresh {
    /// Listed in `BGTaskSchedulerPermittedIdentifiers` (`Kento/iOS/Info-iOS.plist`).
    /// It uses the kento name, so the bundle identifier change (#248) doesn't
    /// touch it.
    static let identifier = "com.kafkade.kento.feed-refresh"

    /// Asks iOS for a refresh no sooner than an hour from now. Called each time
    /// the app goes to the background, and when the task runs.
    static func schedule() {
        let request = BGAppRefreshTaskRequest(identifier: identifier)
        request.earliestBeginDate = Date(timeIntervalSinceNow: 60 * 60)
        do {
            try BGTaskScheduler.shared.submit(request)
        } catch {
            // The Simulator can't schedule background tasks.
            print("[feeds] background refresh not scheduled: \(error)")
        }
    }

    /// The task: an automatic refresh of the due feeds, stopped when iOS ends
    /// the task's time (FR-017).
    @MainActor
    static func run(bootstrap: LibraryBootstrap) async {
        schedule()
        guard case let .ready(environment) = bootstrap.state else { return }
        await environment.feeds.refreshInBackground()
    }
}

extension Scene {
    /// Registers the background feed refresh with the scene.
    func kentoFeedBackgroundTasks(bootstrap: LibraryBootstrap) -> some Scene {
        backgroundTask(.appRefresh(BackgroundRefresh.identifier)) {
            await BackgroundRefresh.run(bootstrap: bootstrap)
        }
    }
}
