import UIKit

/// The system clipboard, for the feed list's Copy Address.
enum Clipboard {
    static func copy(_ text: String) {
        UIPasteboard.general.string = text
    }
}
