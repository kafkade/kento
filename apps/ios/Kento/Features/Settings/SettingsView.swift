import KentoKit
import SwiftUI
import UniformTypeIdentifiers

/// Settings and data-management surface: storage details, and backup,
/// restore, undo, and export (spec 001, `contracts/backup-ui.md`).
///
/// - **Back Up Library** writes the canonical archive (optionally
///   passphrase-protected) and hands it to Save to Files.
/// - **Restore from Backup** checks the picked file first, shows what it
///   contains, and only replaces the library after confirmation. The replaced
///   library is kept so the restore can be undone once.
/// - **Export** writes subscriptions as OPML or the library as JSON for the
///   share sheet.
///
/// The flows live in ``BackupController``; this view lays them out.
struct SettingsView: View {
    @EnvironmentObject private var environment: AppEnvironment
    @Environment(\.dismiss) private var dismiss

    @StateObject private var controller: BackupController
    @State private var info: StorageInfo?
    @State private var showingImporter = false
    @State private var showingBackupOptions = false
    @State private var showingUndoConfirmation = false
    @State private var showingRemoveConfirmation = false
    @State private var passphrase = ""

    init(environment: AppEnvironment) {
        _controller = StateObject(wrappedValue: BackupController(environment: environment))
    }

    private var library: Library { environment.library }

    var body: some View {
        NavigationStack {
            Form {
                storageSection
                backupSection
                exportSection
                aboutSection
            }
            .navigationTitle("Settings")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Done") { dismiss() }
                        .disabled(controller.isBlocking)
                }
            }
            .onAppear {
                info = library.storageInfo()
                controller.refreshPrevious()
            }
            .onReceive(NotificationCenter.default.publisher(for: .kentoLibraryDidChange)) { _ in
                info = library.storageInfo()
            }
            .fileImporter(
                isPresented: $showingImporter,
                allowedContentTypes: [.zip, .data],
                allowsMultipleSelection: false
            ) { result in
                switch result {
                case let .success(urls):
                    if let url = urls.first { controller.beginRestore(from: url) }
                case let .failure(error):
                    controller.banner = Banner(title: "Restore Failed", message: error.localizedDescription)
                }
            }
            .sheet(item: $controller.confirmation) { confirmation in
                RestoreConfirmationView(
                    confirmation: confirmation,
                    onConfirm: { controller.confirmRestore(keepPrevious: $0) },
                    onCancel: { controller.cancelRestore() }
                )
            }
            .sheet(isPresented: $showingBackupOptions) {
                BackupOptionsView(
                    onBackUp: { passphrase in
                        showingBackupOptions = false
                        controller.backUp(passphrase: passphrase)
                    },
                    onCancel: { showingBackupOptions = false }
                )
            }
            .sheet(item: $controller.exported) { file in
                ExportReadyView(file: file) { controller.exported = nil }
            }
            .fileExporter(
                isPresented: Binding(
                    get: { controller.backupDocument != nil },
                    set: { if !$0 { controller.backupDocument = nil } }
                ),
                document: controller.backupDocument,
                contentType: controller.backupDocument?.contentType ?? .zip,
                defaultFilename: controller.backupDocument?.filename
            ) { result in
                if case let .failure(error) = result {
                    controller.banner = Banner(title: "Backup Not Saved", message: error.localizedDescription)
                }
            }
            .alert(
                controller.passphraseWasWrong ? "Wrong Passphrase" : "Enter Passphrase",
                isPresented: Binding(
                    get: { controller.passphraseRequest != nil },
                    set: { if !$0, controller.passphraseRequest != nil { controller.cancelPassphrase() } }
                )
            ) {
                SecureField("Passphrase", text: $passphrase)
                Button("Restore") {
                    let entered = passphrase
                    passphrase = ""
                    controller.submitPassphrase(entered)
                }
                Button("Cancel", role: .cancel) {
                    passphrase = ""
                    controller.cancelPassphrase()
                }
            } message: {
                Text(controller.passphraseWasWrong
                    ? BackupController.message(for: RestoreError.WrongPassphraseOrDamaged)
                    : "This backup is protected with a passphrase.")
            }
            .confirmationDialog(
                "Undo Last Restore?",
                isPresented: $showingUndoConfirmation,
                titleVisibility: .visible
            ) {
                Button("Undo Restore", role: .destructive) { controller.undoLastRestore() }
            } message: {
                Text("Put back the library replaced on \(replacedAt)? Changes made since then will be lost.")
            }
            .confirmationDialog(
                "Remove Previous Library?",
                isPresented: $showingRemoveConfirmation,
                titleVisibility: .visible
            ) {
                Button("Remove", role: .destructive) { controller.removePrevious() }
            } message: {
                Text("You won't be able to undo the last restore.")
            }
            .alert(item: $controller.banner) { banner in
                Alert(
                    title: Text(banner.title),
                    message: Text(banner.message),
                    dismissButton: .default(Text("OK"))
                )
            }
            .overlay {
                if controller.isBlocking {
                    BlockingProgressView(
                        title: controller.activity == .undoing ? "Undoing Restore…" : "Restoring Library…"
                    )
                }
            }
        }
        .interactiveDismissDisabled(controller.isBlocking)
    }

    private var replacedAt: String {
        controller.previous.map { RestoreConfirmationView.formatted($0.replacedAt) } ?? ""
    }

    // MARK: - Sections

    @ViewBuilder private var storageSection: some View {
        Section("Storage") {
            LabeledContent(
                "Store",
                value: environment.usingPersistentStore ? "On-device SQLite" : "In-memory (fallback)"
            )
            if let info {
                LabeledContent("Documents", value: "\(info.documentCount)")
                LabeledContent("Highlights", value: "\(info.highlightCount)")
                LabeledContent("Schema version", value: "\(info.schemaVersion)")
            }
        }
    }

    @ViewBuilder private var backupSection: some View {
        Section {
            Button {
                showingBackupOptions = true
            } label: {
                progressLabel("Back Up Library…", systemImage: "square.and.arrow.up", busy: .backingUp)
            }
            .disabled(controller.isBusy)

            Button(role: .destructive) {
                showingImporter = true
            } label: {
                progressLabel("Restore from Backup…", systemImage: "square.and.arrow.down", busy: .checking)
            }
            .disabled(controller.isBusy)

            if let previous = controller.previous {
                Button(role: .destructive) {
                    showingUndoConfirmation = true
                } label: {
                    Label("Undo Last Restore…", systemImage: "arrow.uturn.backward")
                }
                .disabled(controller.isBusy)

                LabeledContent(
                    "Previous library",
                    value: ByteCountFormatter.string(fromByteCount: Int64(previous.sizeBytes), countStyle: .file)
                )
                Button("Remove Previous Library", role: .destructive) {
                    showingRemoveConfirmation = true
                }
                .disabled(controller.isBusy)
            }
        } header: {
            Text("Backup")
        } footer: {
            Text("Backups use kento's portable format, shared with the desktop app. A backup without a passphrase holds your whole library unencrypted. Restoring replaces the entire library on this device; you can undo the last restore once.")
        }
    }

    @ViewBuilder private var exportSection: some View {
        Section {
            Button {
                controller.export(.opml)
            } label: {
                Label("Export Subscriptions (OPML)", systemImage: "dot.radiowaves.up.forward")
            }
            .disabled(controller.isBusy)
            Button {
                controller.export(.json)
            } label: {
                Label("Export Library (JSON)", systemImage: "curlybraces")
            }
            .disabled(controller.isBusy)
        } header: {
            Text("Export")
        } footer: {
            Text("Open formats for other apps. To move your library between devices, use a backup.")
        }
    }

    @ViewBuilder private var aboutSection: some View {
        Section("About") {
            LabeledContent("kento-core", value: environment.coreVersion)
        }
    }

    @ViewBuilder private func progressLabel(
        _ title: String,
        systemImage: String,
        busy: BackupController.Activity
    ) -> some View {
        HStack {
            Label(title, systemImage: systemImage)
            if controller.activity == busy {
                Spacer()
                ProgressView()
                    .accessibilityLabel("In progress")
            }
        }
    }
}

#Preview {
    let environment = AppEnvironment()
    SettingsView(environment: environment)
        .environmentObject(environment)
}
