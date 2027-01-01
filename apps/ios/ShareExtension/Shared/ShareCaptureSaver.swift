import Foundation
import UniformTypeIdentifiers

/// Reads what was shared and stages it, for the share extension on iPhone and
/// Mac (ADR-021). Each platform's `ShareViewController` shows the progress and
/// the result; this does the work: pull a URL, a text selection, and a
/// best-effort title out of the item providers, and write exactly one atomic
/// JSON record to the staging folder. No network, no extraction, no database.
enum ShareCaptureSaver {
    /// What happened, with the message the extension shows.
    enum Outcome {
        case saved, nothingToSave, unavailable, failed

        var message: String {
            switch self {
            case .saved: "Saved to kento"
            case .nothingToSave: "Nothing to save"
            case .unavailable: "Sharing unavailable"
            case .failed: "Couldn't save"
            }
        }

        var succeeded: Bool { self == .saved }
    }

    static func save(_ items: [NSExtensionItem]) async -> Outcome {
        guard let capture = await extractCapture(from: items) else { return .nothingToSave }
        guard let inbox = StagingInbox.shared() else { return .unavailable }
        do {
            try inbox.write(capture)
            return .saved
        } catch {
            return .failed
        }
    }

    /// Builds a ``StagedCapture`` from the extension's item providers, or `nil`
    /// when the shared content carries neither a URL nor text.
    private static func extractCapture(from items: [NSExtensionItem]) async -> StagedCapture? {

        var url: String?
        var text: String?
        var pageTitle: String?

        for item in items {
            // The share sheet's own title/summary is a best-effort page title we
            // can record without a fetch.
            if pageTitle == nil, let title = item.attributedTitle?.string, !title.isEmpty {
                pageTitle = title
            }
            let contentText = item.attributedContentText?.string

            for provider in item.attachments ?? [] {
                if url == nil, let loaded = await loadURL(from: provider) {
                    url = loaded
                } else if text == nil, let loaded = await loadText(from: provider) {
                    text = loaded
                }
            }

            // A URL share often surfaces the page title as the content text; a
            // plain-text share surfaces the selection there instead.
            if let contentText, !contentText.isEmpty {
                if url != nil, text == nil {
                    pageTitle = pageTitle ?? contentText
                } else if url == nil, text == nil {
                    text = contentText
                }
            }
        }

        return makeCapture(url: url, text: text, pageTitle: pageTitle)
    }

    /// Chooses the `content_kind` from what was actually captured, trimming empty
    /// values, and stamps the originating bundle id for provenance.
    private static func makeCapture(url: String?, text: String?, pageTitle: String?) -> StagedCapture? {
        let url = url?.trimmingCharacters(in: .whitespacesAndNewlines)
        let text = text?.trimmingCharacters(in: .whitespacesAndNewlines)
        let title = pageTitle?.trimmingCharacters(in: .whitespacesAndNewlines)
        let cleanURL = (url?.isEmpty == false) ? url : nil
        let cleanText = (text?.isEmpty == false) ? text : nil
        let cleanTitle = (title?.isEmpty == false) ? title : nil
        let source = Bundle.main.bundleIdentifier

        switch (cleanURL, cleanText) {
        case let (someURL?, someText?):
            return StagedCapture(
                contentKind: .urlWithSelection,
                url: someURL,
                selectedText: someText,
                pageTitle: cleanTitle,
                sourceApp: source
            )
        case let (someURL?, nil):
            return StagedCapture(
                contentKind: .url,
                url: someURL,
                pageTitle: cleanTitle,
                sourceApp: source
            )
        case let (nil, someText?):
            return StagedCapture(
                contentKind: .text,
                selectedText: someText,
                pageTitle: cleanTitle,
                sourceApp: source
            )
        case (nil, nil):
            return nil
        }
    }

    // MARK: - Provider loading

    private static func loadURL(from provider: NSItemProvider) async -> String? {
        guard provider.hasItemConformingToTypeIdentifier(UTType.url.identifier) else { return nil }
        return await withCheckedContinuation { continuation in
            provider.loadItem(forTypeIdentifier: UTType.url.identifier, options: nil) { value, _ in
                if let pageURL = value as? URL {
                    continuation.resume(returning: pageURL.absoluteString)
                } else if let string = value as? String {
                    continuation.resume(returning: string)
                } else {
                    continuation.resume(returning: nil)
                }
            }
        }
    }

    private static func loadText(from provider: NSItemProvider) async -> String? {
        let identifier = UTType.plainText.identifier
        guard provider.hasItemConformingToTypeIdentifier(identifier) else { return nil }
        return await withCheckedContinuation { continuation in
            provider.loadItem(forTypeIdentifier: identifier, options: nil) { value, _ in
                if let string = value as? String {
                    continuation.resume(returning: string)
                } else if let data = value as? Data {
                    continuation.resume(returning: String(data: data, encoding: .utf8))
                } else {
                    continuation.resume(returning: nil)
                }
            }
        }
    }
}
