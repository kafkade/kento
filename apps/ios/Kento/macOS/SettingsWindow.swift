import SwiftUI

/// The Mac Settings window (⌘,): the shared ``SettingsForm`` for the open
/// library.
struct SettingsWindow: View {
    @ObservedObject var bootstrap: LibraryBootstrap

    var body: some View {
        switch bootstrap.state {
        case let .ready(environment):
            SettingsWindowContent(environment: environment)
                .environmentObject(environment)
        case .failed:
            ContentUnavailableView(
                "Library Unavailable",
                systemImage: "externaldrive.badge.exclamationmark",
                description: Text("Settings are available once kento can open your library.")
            )
            .frame(width: 420, height: 240)
        }
    }
}

private struct SettingsWindowContent: View {
    @StateObject private var controller: BackupController

    init(environment: AppEnvironment) {
        _controller = StateObject(wrappedValue: BackupController(environment: environment))
    }

    var body: some View {
        SettingsForm(controller: controller)
            .formStyle(.grouped)
            .frame(width: 480)
            .frame(minHeight: 420, idealHeight: 560)
    }
}
