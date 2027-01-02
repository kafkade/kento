import Foundation
import KentoKit

extension Notification.Name {
    /// Posted whenever review state changes (a highlight is captured or deleted,
    /// or a card is graded) so the Review tab's due-count badge can refresh
    /// without polling. Kept app-level so any surface can raise it.
    static let kentoReviewStateChanged = Notification.Name("kentoReviewStateChanged")

    /// Posted after a bulk change to the whole library (a backup restore) so
    /// every list surface reloads from the core instead of showing stale rows.
    static let kentoLibraryDidChange = Notification.Name("kentoLibraryDidChange")
}

/// The app's dependency-injection container and single owner of the Rust core
/// handle.
///
/// One `AppEnvironment` exists per open library: ``LibraryBootstrap`` creates it
/// once `Library.open` succeeds, and injects it into the view tree with
/// `.environmentObject`, so every screen shares a single `Library`. There is no
/// environment without a durable library: if the open fails, the app shows
/// ``LibraryUnavailableView`` instead, and share captures stay staged (R-02,
/// ADR-034 D-12).
///
/// `Library` is a reference-type UniFFI object handle whose reads are
/// synchronous and thread-safe (ADR-019), so it is safe to hold here and call
/// from view models.
@MainActor
final class AppEnvironment: ObservableObject {
    /// The stateful entry point into `kento-core`, backed by the on-device
    /// SQLite store at `storage.databaseURL` (#118). SwiftUI previews use the
    /// in-memory demo library instead (``preview()``).
    let library: Library

    /// Where the on-device store lives (ADR-020).
    let storage: StorageLocation

    /// The resolved `kento-core` version, surfaced in the UI as provenance.
    let coreVersion: String

    /// The share-extension staging drop folder (ADR-021), or `nil` when the App
    /// Group is unavailable (a bare Simulator with no signing team), or in
    /// previews. When `nil`, share-sheet capture is inert and finalization is a
    /// no-op.
    let staging: StagingInbox?

    /// `true` while a backup restore or undo is being checked or applied
    /// (spec 001, FR-013). Share captures wait in the staging folder meanwhile,
    /// so none lands in a library that is about to be replaced; they are
    /// ingested once, into the resulting library, when this turns `false`.
    @Published var isRestoring = false {
        didSet {
            if oldValue, !isRestoring { finalizePendingCaptures() }
            // A refresh never writes into a library being replaced (spec 002).
            if isRestoring { feeds.cancel() }
        }
    }

    /// The reader's feeds and the one refresh in flight (spec 002). It never
    /// starts a refresh while ``isRestoring`` is `true`.
    let feeds: FeedRefresher

    /// The capture drain in flight, if any; a restore waits for it so no
    /// capture is ingested into the library being replaced.
    private var finalizeTask: Task<Void, Never>?

    /// Waits for an in-flight capture drain to finish.
    func waitForPendingCaptures() async {
        await finalizeTask?.value
    }

    init(library: Library, storage: StorageLocation, staging: StagingInbox?) {
        self.library = library
        self.storage = storage
        self.staging = staging
        self.coreVersion = libraryVersion()
        self.feeds = FeedRefresher(library: library)
        feeds.isRestoring = { [weak self] in self?.isRestoring ?? false }
    }

    /// Opens the on-device library at `storage.databaseURL` (#118). A new
    /// library starts empty; nothing is seeded into it (R-01).
    ///
    /// - Throws: the core's error when the database can't be opened or
    ///   migrated. The caller shows it; there is no in-memory fallback (R-02).
    static func open(storage: StorageLocation, staging: StagingInbox?) throws -> AppEnvironment {
        let library = try Library.open(path: storage.databaseURL.path)
        let environment = AppEnvironment(library: library, storage: storage, staging: staging)
        environment.logBootstrap()
        return environment
    }

    /// An environment over the in-memory demo library, for SwiftUI previews
    /// only. It has no staging folder, so it never drains share captures.
    static func preview() -> AppEnvironment {
        AppEnvironment(library: Library(), storage: .resolve(), staging: nil)
    }

    /// Drains any captures the share extension has staged into the library, then
    /// notifies list surfaces to reload if anything changed.
    ///
    /// Runs the ingestion off the main actor (core reads/writes are synchronous
    /// and thread-safe per ADR-019) and posts ``Notification/Name/kentoLibraryDidChange``
    /// back on the main actor. Called on launch and on every foreground, so a
    /// page saved from the share sheet appears the next time the app is seen.
    func finalizePendingCaptures() {
        guard let staging, !isRestoring else { return }
        let library = self.library
        finalizeTask = Task.detached(priority: .utility) {
            let result = StagingFinalizer(library: library, inbox: staging).drain()
            guard result.didChange else { return }
            await MainActor.run {
                NotificationCenter.default.post(name: .kentoLibraryDidChange, object: nil)
                NotificationCenter.default.post(name: .kentoReviewStateChanged, object: nil)
            }
        }
    }

    private func logBootstrap() {
        let backing = storage.usingAppGroup ? "App Group" : "app container (fallback)"
        print("[bootstrap] kento-core \(coreVersion)")
        print("[bootstrap] storage: \(backing) → \(storage.databaseURL.path)")
        print("[bootstrap] blobs (backup-excluded): \(storage.blobsURL.path)")
        if let staging {
            print("[bootstrap] share staging: \(staging.directory.path)")
        } else {
            print("[bootstrap] share staging: unavailable (App Group not provisioned)")
        }
    }
}
