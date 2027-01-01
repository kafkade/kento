import Foundation

/// Opens the on-device library at launch and owns the outcome (R-01, R-02,
/// ADR-034 D-12).
///
/// Either the library opens and the app gets an ``AppEnvironment``, or the open
/// fails and the app shows ``LibraryUnavailableView`` with the error and
/// recovery steps. There is no in-memory fallback: a library that isn't on disk
/// would lose whatever was saved into it, and share captures are drained only
/// by an ``AppEnvironment``, so while the library is unavailable they stay in
/// the staging folder, untouched, until an open succeeds.
@MainActor
final class LibraryBootstrap: ObservableObject {
    enum State {
        case ready(AppEnvironment)
        case failed(LibraryOpenFailure)
    }

    @Published private(set) var state: State

    init() {
        #if DEBUG
        DebugHooks.resetIfRequested()
        DebugHooks.stageCaptureIfRequested(into: StagingInbox.shared())
        #endif
        state = Self.attempt()
    }

    /// Tries to open the library again, for the failure screen's Try Again.
    func retry() {
        state = Self.attempt()
    }

    private static func attempt() -> State {
        let storage = StorageLocation.resolve()
        let staging = StagingInbox.shared()
        do {
            #if DEBUG
            try DebugHooks.failOpenIfRequested()
            #endif
            return .ready(try AppEnvironment.open(storage: storage, staging: staging))
        } catch {
            print("[bootstrap] failed to open the library at \(storage.databaseURL.path): \(error)")
            return .failed(LibraryOpenFailure(
                detail: String(describing: error),
                waitingCaptures: staging?.pending().count ?? 0
            ))
        }
    }
}

/// Why the library couldn't be opened, for ``LibraryUnavailableView``.
struct LibraryOpenFailure: Equatable {
    /// The core's error, shown under "Details" for a bug report.
    let detail: String
    /// Share captures waiting in the staging folder; they are kept until the
    /// library opens.
    let waitingCaptures: Int
}

#if DEBUG
/// Launch arguments the UI tests use to reach states a person can't easily
/// produce (`-KentoUITestReset YES`, `-KentoForceOpenFailure YES`,
/// `-KentoStageCapture <url>`). Not compiled into release builds.
private enum DebugHooks {
    struct ForcedOpenFailure: Error, CustomStringConvertible {
        var description: String { "KentoForceOpenFailure is set" }
    }

    /// Deletes the library, the restore working copies, and any staged captures,
    /// so each UI test starts from a fresh install.
    static func resetIfRequested() {
        guard UserDefaults.standard.bool(forKey: "KentoUITestReset") else { return }
        let fileManager = FileManager.default
        let root = StorageLocation.resolve().root
        for url in (try? fileManager.contentsOfDirectory(at: root, includingPropertiesForKeys: nil)) ?? [] {
            try? fileManager.removeItem(at: url)
        }
        if let staging = StagingInbox.shared() {
            try? fileManager.removeItem(at: staging.directory)
        }
    }

    static func failOpenIfRequested() throws {
        if UserDefaults.standard.bool(forKey: "KentoForceOpenFailure") {
            throw ForcedOpenFailure()
        }
    }

    /// Stages one capture the way the share extension does, so a test can
    /// follow it from the staging folder into the library.
    static func stageCaptureIfRequested(into staging: StagingInbox?) {
        guard let url = UserDefaults.standard.string(forKey: "KentoStageCapture") else { return }
        guard let staging else {
            print("[debug] KentoStageCapture ignored: the App Group is unavailable")
            return
        }
        do {
            try staging.write(StagedCapture(contentKind: .url, url: url, pageTitle: url, sourceApp: "ui-test"))
        } catch {
            print("[debug] KentoStageCapture failed: \(error)")
        }
    }
}
#endif
