import SwiftUI

/// The Mac refreshes feeds when it's open (launch, becoming active, ⌘R); it has
/// no background refresh (spec 002, D4).
enum BackgroundRefresh {
    static func schedule() {}
}

extension Scene {
    func kentoFeedBackgroundTasks(bootstrap: LibraryBootstrap) -> some Scene {
        self
    }
}
