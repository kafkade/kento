import SwiftUI

/// Settings on iPhone: the shared ``SettingsForm`` in a sheet with Done. Done
/// and swipe-to-dismiss are off while a restore or undo replaces the library.
struct SettingsView: View {
    @Environment(\.dismiss) private var dismiss
    @StateObject private var controller: BackupController

    init(environment: AppEnvironment) {
        _controller = StateObject(wrappedValue: BackupController(environment: environment))
    }

    var body: some View {
        NavigationStack {
            SettingsForm(controller: controller)
                .navigationTitle("Settings")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Done") { dismiss() }
                            .disabled(controller.isBlocking)
                    }
                }
        }
        .interactiveDismissDisabled(controller.isBlocking)
    }
}

#Preview {
    let environment = AppEnvironment.preview()
    SettingsView(environment: environment)
        .environmentObject(environment)
}
