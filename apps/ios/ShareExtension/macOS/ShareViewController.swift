import AppKit

/// The kento **share extension** on Mac — the entry point when a user picks
/// *kento* from the Share menu in Safari or any app.
///
/// Like the iPhone extension it only stages the capture (``ShareCaptureSaver``,
/// ADR-021); the app adds it to the library the next time it's active. Mac
/// shows the extension in a small sheet, so this is a compact status line that
/// closes itself.
final class ShareViewController: NSViewController {
    private let statusLabel = NSTextField(labelWithString: "Saving…")
    private let activity = NSProgressIndicator()

    override func loadView() {
        let container = NSView()
        preferredContentSize = NSSize(width: 260, height: 64)

        activity.style = .spinning
        activity.controlSize = .small
        activity.translatesAutoresizingMaskIntoConstraints = false
        activity.startAnimation(nil)

        statusLabel.font = .preferredFont(forTextStyle: .headline)
        statusLabel.translatesAutoresizingMaskIntoConstraints = false

        container.addSubview(activity)
        container.addSubview(statusLabel)
        NSLayoutConstraint.activate([
            activity.leadingAnchor.constraint(equalTo: container.leadingAnchor, constant: 20),
            activity.centerYAnchor.constraint(equalTo: container.centerYAnchor),
            statusLabel.leadingAnchor.constraint(equalTo: activity.trailingAnchor, constant: 10),
            statusLabel.trailingAnchor.constraint(lessThanOrEqualTo: container.trailingAnchor, constant: -20),
            statusLabel.centerYAnchor.constraint(equalTo: container.centerYAnchor),
        ])
        view = container
    }

    override func viewDidAppear() {
        super.viewDidAppear()
        Task {
            let items = (extensionContext?.inputItems as? [NSExtensionItem]) ?? []
            let outcome = await ShareCaptureSaver.save(items)
            await finish(message: outcome.message, success: outcome.succeeded)
        }
    }

    /// Shows the result for a moment, then completes the extension request.
    @MainActor
    private func finish(message: String, success: Bool) async {
        activity.stopAnimation(nil)
        activity.isHidden = true
        statusLabel.stringValue = message

        try? await Task.sleep(nanoseconds: 550_000_000)

        if success {
            extensionContext?.completeRequest(returningItems: [], completionHandler: nil)
        } else {
            extensionContext?.cancelRequest(withError: NSError(domain: "dev.pergamon.share", code: 1))
        }
    }
}
