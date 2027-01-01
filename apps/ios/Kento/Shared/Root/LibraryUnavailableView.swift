import SwiftUI
#if canImport(UIKit)
import UIKit
#else
import AppKit
#endif

/// Shown instead of the app when the on-device library can't be opened (R-02).
///
/// It says what happened, that nothing was changed, and what to try. Share
/// captures wait in the staging folder and are added once the library opens.
struct LibraryUnavailableView: View {
    let failure: LibraryOpenFailure
    let onRetry: () -> Void

    var body: some View {
        NavigationStack {
            List {
                Section {
                    Label {
                        VStack(alignment: .leading, spacing: 6) {
                            Text("kento can't open your library")
                                .font(.headline)
                            Text("Nothing in it has been changed or deleted.")
                                .foregroundStyle(.secondary)
                        }
                    } icon: {
                        Image(systemName: "externaldrive.badge.exclamationmark")
                            .foregroundStyle(.orange)
                    }
                    .accessibilityElement(children: .combine)

                    if failure.waitingCaptures > 0 {
                        Text(waitingText)
                            .accessibilityIdentifier("library-unavailable-waiting")
                    }
                }

                Section("What to try") {
                    Button(action: onRetry) {
                        Label("Try Again", systemImage: "arrow.clockwise")
                    }
                    .accessibilityIdentifier("library-unavailable-retry")
                    Text("If this device is almost full, free up some space, then try again.")
                    Text("Restart this device, then open kento.")
                    Text("If it still won't open, copy the details and include them when you report the problem.")
                }

                Section("Details") {
                    Text(failure.detail)
                        .font(.footnote.monospaced())
                        .textSelection(.enabled)
                    Button(action: copyDetails) {
                        Label("Copy Details", systemImage: "doc.on.doc")
                    }
                }
            }
            .navigationTitle("Library Unavailable")
        }
        .accessibilityIdentifier("library-unavailable")
    }

    private func copyDetails() {
        #if canImport(UIKit)
        UIPasteboard.general.string = failure.detail
        #else
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(failure.detail, forType: .string)
        #endif
    }

    private var waitingText: String {
        failure.waitingCaptures == 1
            ? "1 item you shared is waiting and will be added when your library opens."
            : "\(failure.waitingCaptures) items you shared are waiting and will be added when your library opens."
    }
}

#Preview {
    LibraryUnavailableView(
        failure: LibraryOpenFailure(detail: "Storage(message: \"database disk image is malformed\")", waitingCaptures: 2),
        onRetry: {}
    )
}
