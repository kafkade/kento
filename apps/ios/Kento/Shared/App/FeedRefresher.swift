import Foundation
import KentoKit
import Network
import SwiftUI

/// Owns the reader's feed subscriptions in the app: the list the feed screens
/// show, the one refresh in flight, and the status line (spec 002,
/// contracts/feeds-ui.md).
///
/// Core calls are synchronous and may block on the network (ADR-019), so every
/// subscribe and refresh runs in a detached task, as
/// ``AppEnvironment/finalizePendingCaptures()`` does. Nothing here shows an
/// alert: outcomes go to the status line (FR-014, SC-005).
@MainActor
final class FeedRefresher: ObservableObject {
    /// Subscribed feeds, by title (case-insensitive), as `Library.feeds()`
    /// returns them.
    @Published private(set) var subscriptions: [FeedSubscription] = []

    /// Every feed folder; the feed screens hide empty ones.
    @Published private(set) var folders: [FeedFolderView] = []

    /// `true` while a refresh the reader started is running. Automatic
    /// refreshes show nothing while they run (contracts/feeds-ui.md).
    @Published private(set) var isRefreshing = false

    /// `true` after a refresh in which no feed could connect, until one can.
    @Published private(set) var isOffline = false

    /// A one-off line shown in place of "Updated …", such as "Subscribed to
    /// {title}: {n} new items". The next refresh clears it.
    @Published private(set) var message: String?

    private let library: Library

    /// Whether a restore is being checked or applied; no refresh starts then.
    var isRestoring: () -> Bool = { false }
    private var refreshTask: Task<FeedRefreshReport, Never>?

    private let monitor = NWPathMonitor()
    /// The network path's last status, or `nil` before the first update.
    private var pathStatus: NWPath.Status?
    /// An automatic refresh asked for before the first path update.
    private var automaticPending = false
    nonisolated(unsafe) private var libraryObserver: NSObjectProtocol?

    init(library: Library) {
        self.library = library
        reload()
        monitor.pathUpdateHandler = { [weak self] path in
            let status = path.status
            Task { @MainActor in self?.pathChanged(status) }
        }
        monitor.start(queue: DispatchQueue(label: "kento.feed-refresher.path"))
        // A restore replaces the whole library, feeds included.
        libraryObserver = NotificationCenter.default.addObserver(
            forName: .kentoLibraryDidChange, object: nil, queue: .main
        ) { [weak self] _ in
            Task { @MainActor in self?.reload() }
        }
    }

    deinit {
        monitor.cancel()
        if let libraryObserver { NotificationCenter.default.removeObserver(libraryObserver) }
    }

    // MARK: - What the screens show

    /// Feeds whose last fetch, or several, failed.
    var failingFeeds: [FeedSubscription] { subscriptions.filter(\.health.isFailing) }

    /// When any feed last updated successfully.
    var lastUpdated: Date? { subscriptions.compactMap(\.lastSuccessDate).max() }

    /// The first part of the status line: the subscribe message, offline, or
    /// when feeds last updated. `nil` when there is nothing to say.
    func statusText(now: Date = .now) -> String? {
        if isOffline { return "Offline: showing what's already here" }
        if let message { return message }
        guard let lastUpdated else { return nil }
        return "Updated \(Self.relative(lastUpdated, now: now))"
    }

    /// "1 feed couldn't update" or "{n} feeds couldn't update", or `nil` when no
    /// feed is failing.
    var failingText: String? {
        Self.failingText(count: failingFeeds.count)
    }

    static func failingText(count: Int) -> String? {
        switch count {
        case 0: nil
        case 1: "1 feed couldn't update"
        default: "\(count) feeds couldn't update"
        }
    }

    /// "just now" within a minute, otherwise "12 minutes ago" or "yesterday".
    static func relative(_ date: Date, now: Date = .now) -> String {
        if now.timeIntervalSince(date) < 60 { return "just now" }
        return date.formatted(.relative(presentation: .named, unitsStyle: .wide))
    }

    /// Reads the feeds and folders again from the library. Never touches the
    /// network, and the core never holds the database during a fetch (N-08).
    func reload() {
        subscriptions = library.feeds()
        folders = library.feedFolders()
    }

    // MARK: - Refreshing

    /// Launch, return to the foreground, and background refresh: checks due
    /// feeds, only when the device has a usable network path (research R4).
    func refreshAutomatically() {
        guard let pathStatus else {
            automaticPending = true
            return
        }
        guard pathStatus == .satisfied else { return }
        Task { await refresh(.automatic) }
    }

    /// Runs the background task's refresh (iPhone, D4), returning when it ends.
    /// Skips the run when the device is offline.
    func refreshInBackground() async {
        if pathStatus == nil { pathStatus = monitor.currentPath.status }
        guard pathStatus == .satisfied else { return }
        _ = await withTaskCancellationHandler {
            await refresh(.automatic)
        } onCancel: { [library] in
            library.cancelFeedRefresh()
        }
    }

    /// Refreshes with `trigger` and returns when it's done. One refresh runs at
    /// a time: a reader's refresh waits for one already running, then runs; an
    /// automatic one is dropped instead. `announce` reads the outcome to
    /// VoiceOver, for refreshes the reader started.
    @discardableResult
    func refresh(_ trigger: RefreshTrigger, announce: Bool = false) async -> FeedRefreshReport? {
        if let running = refreshTask {
            if trigger == .automatic { return nil }
            _ = await running.value
            if refreshTask != nil { return nil }
        }
        guard !isRestoring() else { return nil }

        let library = self.library
        let task = Task.detached(priority: trigger == .automatic ? .utility : .userInitiated) {
            library.refreshFeeds(trigger: trigger)
        }
        refreshTask = task
        isRefreshing = trigger != .automatic
        let report = await task.value
        refreshTask = nil
        isRefreshing = false
        finish(report, announce: announce)
        return report
    }

    /// Stops the running refresh: feeds already done are kept (FR-017).
    /// Returns at once.
    func cancel() {
        guard refreshTask != nil else { return }
        library.cancelFeedRefresh()
    }

    private func finish(_ report: FeedRefreshReport, announce: Bool) {
        guard !report.alreadyRunning else { return }
        if report.offline {
            isOffline = true
        } else if report.feedsChecked > 0 {
            isOffline = false
        }
        if report.feedsChecked > 0 || report.offline { message = nil }
        reload()
        if report.newItems > 0 {
            NotificationCenter.default.post(name: .kentoLibraryDidChange, object: nil)
        }
        if announce {
            let status = [statusText(), failingText].compactMap { $0 }.joined(separator: ". ")
            if !status.isEmpty {
                AccessibilityNotification.Announcement(status).post()
            }
        }
    }

    private func pathChanged(_ status: NWPath.Status) {
        pathStatus = status
        if automaticPending {
            automaticPending = false
            refreshAutomatically()
        }
    }

    // MARK: - Subscribing and unsubscribing

    /// Subscribes to `address` (a feed or a site) off the main actor. The
    /// caller shows the outcome; a subscription that finishes after its form
    /// closed still lands in the list and the inbox.
    func subscribe(address: String) async throws -> SubscribeOutcome {
        let library = self.library
        let outcome = try await Task.detached(priority: .userInitiated) {
            try library.subscribe(address: address)
        }.value
        if case let .subscribed(feed, newItems) = outcome {
            message = "Subscribed to \(feed.title): \(newItems) new \(newItems == 1 ? "item" : "items")"
            reload()
            NotificationCenter.default.post(name: .kentoLibraryDidChange, object: nil)
        }
        return outcome
    }

    /// Unsubscribes from `feed`: untouched inbox items go, and whatever the
    /// reader acted on stays (D2).
    func unsubscribe(_ feed: FeedSubscription) async {
        let library = self.library
        let id = feed.id
        do {
            _ = try await Task.detached(priority: .userInitiated) {
                try library.unsubscribe(feedId: id)
            }.value
        } catch {
            print("[feeds] unsubscribe failed for \(id): \(error)")
        }
        reload()
        NotificationCenter.default.post(name: .kentoLibraryDidChange, object: nil)
    }
}
