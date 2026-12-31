import UIKit

/// The kento **share extension** on iPhone — the entry point when a user taps
/// *kento* in the share sheet from Safari or any app.
///
/// Per **ADR-021**, it does the *minimum work to capture and hand off*
/// (``ShareCaptureSaver``): one atomic JSON record in the staging folder, no
/// network, no extraction, no database. The main app finalizes the capture
/// through the Rust core. Staying this light keeps the extension inside iOS's
/// memory and time budget, so a save completes in well under five seconds.
final class ShareViewController: UIViewController {
    private let statusLabel = UILabel()
    private let activity = UIActivityIndicatorView(style: .medium)

    override func viewDidLoad() {
        super.viewDidLoad()
        configureConfirmationUI()

        Task {
            await handleShare()
        }
    }

    // MARK: - Capture

    private func handleShare() async {
        let items = (extensionContext?.inputItems as? [NSExtensionItem]) ?? []
        let outcome = await ShareCaptureSaver.save(items)
        await finish(message: outcome.message, success: outcome.succeeded)
    }

    // MARK: - UI + completion

    private func configureConfirmationUI() {
        view.backgroundColor = .clear
        let panel = UIView()
        panel.translatesAutoresizingMaskIntoConstraints = false
        panel.backgroundColor = .secondarySystemBackground
        panel.layer.cornerRadius = 14
        view.addSubview(panel)

        statusLabel.text = "Saving…"
        statusLabel.font = .preferredFont(forTextStyle: .headline)
        statusLabel.textColor = .label
        statusLabel.translatesAutoresizingMaskIntoConstraints = false

        activity.translatesAutoresizingMaskIntoConstraints = false
        activity.startAnimating()

        panel.addSubview(activity)
        panel.addSubview(statusLabel)

        NSLayoutConstraint.activate([
            panel.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            panel.centerYAnchor.constraint(equalTo: view.centerYAnchor),
            panel.leadingAnchor.constraint(greaterThanOrEqualTo: view.leadingAnchor, constant: 40),

            activity.leadingAnchor.constraint(equalTo: panel.leadingAnchor, constant: 20),
            activity.centerYAnchor.constraint(equalTo: panel.centerYAnchor),

            statusLabel.leadingAnchor.constraint(equalTo: activity.trailingAnchor, constant: 12),
            statusLabel.trailingAnchor.constraint(equalTo: panel.trailingAnchor, constant: -20),
            statusLabel.topAnchor.constraint(equalTo: panel.topAnchor, constant: 18),
            statusLabel.bottomAnchor.constraint(equalTo: panel.bottomAnchor, constant: -18),
        ])
    }

    /// Shows a brief confirmation, then completes the extension request. Runs on
    /// the main actor because it touches UIKit.
    @MainActor
    private func finish(message: String, success: Bool) async {
        activity.stopAnimating()
        activity.isHidden = true
        statusLabel.text = message

        // A short beat so the user sees the confirmation, then dismiss.
        try? await Task.sleep(nanoseconds: 550_000_000)

        if success {
            extensionContext?.completeRequest(returningItems: [], completionHandler: nil)
        } else {
            let error = NSError(domain: "dev.pergamon.share", code: 1)
            extensionContext?.cancelRequest(withError: error)
        }
    }
}
