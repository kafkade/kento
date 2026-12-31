import Foundation
import KentoKit
import SwiftUI
import UniformTypeIdentifiers

/// Drives backup, restore, undo, and export from Settings (spec 001,
/// `contracts/backup-ui.md`).
///
/// Every call into the core runs off the main actor inside an expiring
/// background activity, so the interface keeps drawing and the system gives
/// the work time to finish if the app is backgrounded. A restore is two steps:
/// `prepareRestore` checks the backup without touching the library, then
/// `commit` replaces it in one transaction (ADR-035). While a restore or undo
/// is in progress, share captures wait (`AppEnvironment.isRestoring`) and the
/// other backup actions are disabled.
@MainActor
final class BackupController: ObservableObject {
    enum Activity: Equatable {
        case checking
        case restoring
        case undoing
        case backingUp
        case exporting
    }

    /// A checked backup waiting for the reader's confirmation.
    struct Confirmation: Identifiable {
        let id = UUID()
        let pending: PendingRestore
        let preview: RestorePreview
        /// Whether there is room to keep the current library for undo.
        let canKeepPrevious: Bool
        let syncConfigured: Bool
    }

    /// A finished export ready to share or save.
    struct ExportedFile: Identifiable {
        let id = UUID()
        let url: URL
        let title: String
    }

    @Published private(set) var activity: Activity?
    @Published var confirmation: Confirmation?
    @Published var passphraseRequest: URL?
    @Published var passphraseWasWrong = false
    @Published var banner: Banner?
    @Published var backupDocument: BackupDocument?
    @Published var exported: ExportedFile?
    @Published private(set) var previous: PreviousLibraryInfo?

    private let environment: AppEnvironment
    private var library: Library { environment.library }

    init(environment: AppEnvironment) {
        self.environment = environment
        refreshPrevious()
    }

    var isBusy: Bool { activity != nil || confirmation != nil || passphraseRequest != nil }

    /// `true` while the library is being replaced: the screen is blocked.
    var isBlocking: Bool { activity == .restoring || activity == .undoing }

    func refreshPrevious() {
        previous = library.previousLibrary()
    }

    // MARK: - Restore

    /// Starts a restore from a file the reader picked.
    func beginRestore(from url: URL) {
        guard !isBusy else { return }
        environment.isRestoring = true
        activity = .checking
        Task {
            await environment.waitForPendingCaptures()
            do {
                let copy = try await Self.background("Reading backup") {
                    try Self.coordinatedCopy(of: url)
                }
                await prepare(copy, passphrase: nil)
            } catch {
                finishRestore()
                banner = Banner(title: "Restore Failed", message: Self.message(for: error))
            }
        }
    }

    /// Retries a protected backup with the passphrase the reader entered.
    func submitPassphrase(_ passphrase: String) {
        guard let copy = passphraseRequest else { return }
        passphraseRequest = nil
        activity = .checking
        Task { await prepare(copy, passphrase: passphrase) }
    }

    func cancelPassphrase() {
        if let copy = passphraseRequest { try? FileManager.default.removeItem(at: copy) }
        passphraseRequest = nil
        passphraseWasWrong = false
        finishRestore()
    }

    private func prepare(_ copy: URL, passphrase: String?) async {
        let library = self.library
        do {
            let pending = try await Self.background("Checking backup") {
                try library.prepareRestore(path: copy.path, passphrase: passphrase)
            }
            try? FileManager.default.removeItem(at: copy)
            passphraseWasWrong = false
            let preview = pending.preview()
            activity = nil
            confirmation = Confirmation(
                pending: pending,
                preview: preview,
                canKeepPrevious: canKeepPrevious(stagedBytes: preview.stagedBytes),
                syncConfigured: library.isSyncConfigured()
            )
        } catch RestoreError.PassphraseRequired {
            activity = nil
            passphraseWasWrong = false
            passphraseRequest = copy
        } catch RestoreError.WrongPassphraseOrDamaged {
            activity = nil
            passphraseWasWrong = true
            passphraseRequest = copy
        } catch {
            try? FileManager.default.removeItem(at: copy)
            finishRestore()
            banner = Banner(title: "Restore Failed", message: Self.message(for: error))
        }
    }

    /// The reader declined the confirmation.
    func cancelRestore() {
        confirmation?.pending.cancel()
        confirmation = nil
        finishRestore()
    }

    /// The reader confirmed; replace the library.
    func confirmRestore(keepPrevious: Bool) {
        guard let confirmation else { return }
        self.confirmation = nil
        activity = .restoring
        let pending = confirmation.pending
        Task {
            do {
                let summary = try await Self.background("Restoring library") {
                    try pending.commit(keepPrevious: keepPrevious)
                }
                libraryReplaced()
                banner = Banner(
                    title: "Restore Complete",
                    message: "Restored \(summary.contentItems - summary.highlights) items, \(summary.highlights) highlights, \(summary.feeds) feeds, and \(summary.reviewCards) review cards."
                )
            } catch {
                banner = Banner(title: "Restore Failed", message: Self.message(for: error))
            }
            finishRestore()
        }
    }

    // MARK: - Undo

    func undoLastRestore() {
        guard !isBusy else { return }
        environment.isRestoring = true
        activity = .undoing
        let library = self.library
        Task {
            await environment.waitForPendingCaptures()
            do {
                _ = try await Self.background("Undoing restore") {
                    try library.undoLastRestore()
                }
                libraryReplaced()
                banner = Banner(title: "Restore Undone", message: "Your previous library is back.")
            } catch {
                banner = Banner(title: "Undo Failed", message: Self.message(for: error))
            }
            finishRestore()
        }
    }

    func removePrevious() {
        do {
            try library.removePreviousLibrary()
        } catch {
            banner = Banner(title: "Couldn't Remove", message: Self.message(for: error))
        }
        refreshPrevious()
    }

    // MARK: - Backup and export

    /// Writes a backup to a temporary file, then offers it to Save to Files.
    func backUp(passphrase: String?) {
        guard !isBusy else { return }
        activity = .backingUp
        let library = self.library
        let protected = passphrase != nil
        let name = "kento-backup-\(Self.timestamp())" + (protected ? ".kentobackup" : ".zip")
        let url = FileManager.default.temporaryDirectory.appendingPathComponent(name)
        Task {
            do {
                _ = try await Self.background("Backing up library") {
                    try library.exportBackup(path: url.path, passphrase: passphrase)
                }
                backupDocument = BackupDocument(url: url, protected: protected)
            } catch {
                banner = Banner(title: "Backup Failed", message: Self.message(for: error))
            }
            activity = nil
        }
    }

    enum ExportKind { case opml, json }

    func export(_ kind: ExportKind) {
        guard !isBusy else { return }
        activity = .exporting
        let library = self.library
        let (name, title) = switch kind {
        case .opml: ("kento-subscriptions.opml", "Subscriptions (OPML)")
        case .json: ("kento-library.json", "Library (JSON)")
        }
        let url = FileManager.default.temporaryDirectory.appendingPathComponent(name)
        Task {
            do {
                _ = try await Self.background("Exporting \(title)") {
                    switch kind {
                    case .opml: try library.exportOpml(path: url.path)
                    case .json: try library.exportJson(path: url.path)
                    }
                }
                exported = ExportedFile(url: url, title: title)
            } catch {
                banner = Banner(title: "Export Failed", message: Self.message(for: error))
            }
            activity = nil
        }
    }

    // MARK: - Helpers

    private func finishRestore() {
        activity = nil
        environment.isRestoring = false
        refreshPrevious()
    }

    private func libraryReplaced() {
        NotificationCenter.default.post(name: .kentoLibraryDidChange, object: nil)
        NotificationCenter.default.post(name: .kentoReviewStateChanged, object: nil)
    }

    /// Room to keep the current library for undo: free space must cover a copy
    /// of it plus the restored library's growth while it is written, with a 10%
    /// margin (research R11).
    private func canKeepPrevious(stagedBytes: UInt64) -> Bool {
        #if DEBUG
        if UserDefaults.standard.bool(forKey: "KentoForceNoRoomForUndo") { return false }
        #endif
        let root = environment.storage.root
        guard
            let values = try? root.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey]),
            let free = values.volumeAvailableCapacityForImportantUsage
        else { return false }
        let live = Self.fileSize(environment.storage.databaseURL)
            + Self.fileSize(environment.storage.databaseURL.appendingPathExtension("wal"))
        let needed = Double(live + stagedBytes) * 1.1
        return Double(free) >= needed
    }

    private nonisolated static func fileSize(_ url: URL) -> UInt64 {
        let size = (try? FileManager.default.attributesOfItem(atPath: url.path)[.size]) as? NSNumber
        return size?.uint64Value ?? 0
    }

    /// Copies a picked file into the temporary directory under file
    /// coordination, which downloads an iCloud Drive file first.
    private nonisolated static func coordinatedCopy(of url: URL) throws -> URL {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        let destination = FileManager.default.temporaryDirectory
            .appendingPathComponent("restore-\(UUID().uuidString)")
            .appendingPathExtension(url.pathExtension)
        var coordinationError: NSError?
        var copyError: Error?
        NSFileCoordinator().coordinate(readingItemAt: url, options: [], error: &coordinationError) { readURL in
            do {
                try FileManager.default.copyItem(at: readURL, to: destination)
            } catch {
                copyError = error
            }
        }
        if let error = coordinationError ?? copyError {
            throw RestoreError.Io(detail: error.localizedDescription)
        }
        return destination
    }

    /// Runs `work` off the main actor, kept alive until it finishes: an
    /// expiring background activity on iPhone; on Mac, which doesn't suspend
    /// apps, a user-initiated activity that keeps the Mac from sleeping.
    private nonisolated static func background<T: Sendable>(
        _ reason: String,
        _ work: @escaping @Sendable () throws -> T
    ) async throws -> T {
        #if os(macOS)
        let activity = ProcessInfo.processInfo.beginActivity(
            options: [.userInitiated, .idleSystemSleepDisabled],
            reason: reason
        )
        defer { ProcessInfo.processInfo.endActivity(activity) }
        return try await Task.detached(priority: .userInitiated) { try work() }.value
        #else
        return try await withCheckedThrowingContinuation { continuation in
            let once = Once()
            ProcessInfo.processInfo.performExpiringActivity(withReason: reason) { _ in
                // Called once to start (on a background thread) and possibly
                // again when time runs out; the work runs only the first time
                // and finishes regardless, since SQLite keeps it all-or-nothing.
                guard once.claim() else { return }
                continuation.resume(with: Result { try work() })
            }
        }
        #endif
    }

    /// One plain sentence per refusal (contracts/backup-ui.md).
    static func message(for error: Error) -> String {
        switch error {
        case RestoreError.NotABackup:
            return "This file isn't a kento backup."
        case RestoreError.Damaged:
            return "This backup is damaged and can't be restored."
        case RestoreError.NewerVersion:
            return "This backup was made by a newer version of kento. Update kento to restore it."
        case RestoreError.InsufficientSpace:
            return "There isn't enough free space to restore this backup."
        case RestoreError.WrongPassphraseOrDamaged:
            return "That passphrase didn't open this backup, or the file is damaged."
        case RestoreError.PassphraseRequired:
            return "This backup is protected with a passphrase."
        case RestoreError.Busy:
            return "Another restore is in progress."
        case RestoreError.NothingToUndo:
            return "There's no restore to undo."
        case RestoreError.Io:
            return "kento couldn't read this file."
        case let KentoError.Storage(message), let KentoError.Internal(message),
             let KentoError.InvalidInput(message), let KentoError.NotFound(message),
             let KentoError.Network(message):
            return message
        default:
            return error.localizedDescription
        }
    }

    private static func timestamp() -> String {
        let formatter = DateFormatter()
        formatter.dateFormat = "yyyy-MM-dd-HHmmss"
        return formatter.string(from: Date())
    }
}

/// Thread-safe "first caller wins" flag.
private final class Once: @unchecked Sendable {
    private let lock = NSLock()
    private var claimed = false

    func claim() -> Bool {
        lock.lock()
        defer { lock.unlock() }
        if claimed { return false }
        claimed = true
        return true
    }
}

/// A lightweight identifiable alert payload.
struct Banner: Identifiable {
    let id = UUID()
    let title: String
    let message: String
}

/// A finished backup file handed to the system's Save to Files dialog.
struct BackupDocument: FileDocument {
    static var readableContentTypes: [UTType] { [.zip, .data] }
    let url: URL
    let protected: Bool

    var contentType: UTType { protected ? .data : .zip }
    var filename: String { url.lastPathComponent }

    init(url: URL, protected: Bool) {
        self.url = url
        self.protected = protected
    }

    init(configuration: ReadConfiguration) throws {
        throw CocoaError(.featureUnsupported)
    }

    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        try FileWrapper(url: url, options: .immediate)
    }
}

// MARK: - Views

/// The preview and confirmation shown before a restore replaces the library.
struct RestoreConfirmationView: View {
    let confirmation: BackupController.Confirmation
    let onConfirm: (_ keepPrevious: Bool) -> Void
    let onCancel: () -> Void

    var body: some View {
        NavigationStack {
            Form {
                Section("This backup") {
                    LabeledContent("Made", value: Self.formatted(confirmation.preview.createdAt))
                    LabeledContent("Items", value: "\(confirmation.preview.items)")
                    LabeledContent("Highlights", value: "\(confirmation.preview.highlights)")
                    LabeledContent("Notes", value: "\(confirmation.preview.notes)")
                    LabeledContent("Feeds", value: "\(confirmation.preview.feeds)")
                    LabeledContent("Review cards", value: "\(confirmation.preview.reviewCards)")
                    if confirmation.preview.encrypted {
                        Label("Protected with a passphrase", systemImage: "lock")
                    }
                }
                Section {
                    if confirmation.canKeepPrevious {
                        Text("Restoring replaces your whole library. You can undo this once.")
                        Button("Replace Library", role: .destructive) { onConfirm(true) }
                    } else {
                        Text("There isn't enough space to keep your current library, so this restore can't be undone.")
                        Button("Restore Without Undo", role: .destructive) { onConfirm(false) }
                    }
                    if confirmation.syncConfigured {
                        Text("Sync will be turned off. Set it up again afterwards.")
                            .foregroundStyle(.secondary)
                    }
                }
            }
            .accessibilityIdentifier("restore-preview")
            .navigationTitle("Restore Backup?")
            .inlineNavigationTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", action: onCancel)
                }
            }
        }
        .interactiveDismissDisabled()
    }

    static func formatted(_ rfc3339: String) -> String {
        // The core writes fractional seconds, which the default options reject.
        let fractional = ISO8601DateFormatter()
        fractional.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        guard let date = fractional.date(from: rfc3339) ?? ISO8601DateFormatter().date(from: rfc3339) else {
            return rfc3339
        }
        return date.formatted(date: .abbreviated, time: .shortened)
    }
}

/// Asks for an optional passphrase, entered twice, before making a backup.
struct BackupOptionsView: View {
    let onBackUp: (_ passphrase: String?) -> Void
    let onCancel: () -> Void

    @State private var protect = false
    @State private var passphrase = ""
    @State private var confirmation = ""
    @State private var reveal = false

    private var mismatch: Bool { protect && !confirmation.isEmpty && passphrase != confirmation }
    private var canBackUp: Bool { !protect || (!passphrase.isEmpty && passphrase == confirmation) }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    Toggle("Protect with a passphrase", isOn: $protect)
                } footer: {
                    Text(protect
                        ? "If you forget the passphrase, the backup can't be opened."
                        : "Without a passphrase, anyone who has the file can read your whole library.")
                }
                if protect {
                    Section {
                        field("Passphrase", text: $passphrase)
                        field("Confirm passphrase", text: $confirmation)
                        Toggle("Show passphrase", isOn: $reveal)
                        if mismatch {
                            Label("The passphrases don't match.", systemImage: "exclamationmark.triangle")
                                .foregroundStyle(.red)
                        }
                    }
                }
            }
            .navigationTitle("Back Up Library")
            .inlineNavigationTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", action: onCancel)
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Back Up") { onBackUp(protect ? passphrase : nil) }
                        .disabled(!canBackUp)
                }
            }
        }
    }

    @ViewBuilder private func field(_ title: String, text: Binding<String>) -> some View {
        if reveal {
            TextField(title, text: text)
                .textContentType(.newPassword)
                .autocorrectionDisabled()
        } else {
            SecureField(title, text: text)
                .textContentType(.newPassword)
        }
    }
}

/// A finished export, offered through the share sheet.
struct ExportReadyView: View {
    let file: BackupController.ExportedFile
    let onDone: () -> Void

    var body: some View {
        NavigationStack {
            VStack(spacing: 16) {
                Image(systemName: "doc.badge.checkmark")
                    .font(.largeTitle)
                    .accessibilityHidden(true)
                Text("\(file.title) is ready.")
                ShareLink(item: file.url) {
                    Label("Share \(file.url.lastPathComponent)", systemImage: "square.and.arrow.up")
                }
                .buttonStyle(.borderedProminent)
            }
            .padding()
            .navigationTitle("Export")
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done", action: onDone)
                }
            }
        }
    }
}

/// Covers the screen while the library is being replaced.
struct BlockingProgressView: View {
    let title: String

    var body: some View {
        ZStack {
            Rectangle().fill(.regularMaterial).ignoresSafeArea()
            VStack(spacing: 12) {
                ProgressView()
                Text(title).font(.headline)
                Text("Keep kento open until this finishes.")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            }
            .padding()
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.updatesFrequently)
    }
}
