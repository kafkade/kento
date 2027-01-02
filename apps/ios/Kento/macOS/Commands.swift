import SwiftUI

/// The Mac's menu commands for the open library: **Refresh Feeds** (⌘R) in the
/// View menu (spec 002).
struct KentoCommands: Commands {
    @ObservedObject var bootstrap: LibraryBootstrap

    var body: some Commands {
        CommandGroup(before: .toolbar) {
            Button("Refresh Feeds") {
                guard case let .ready(environment) = bootstrap.state else { return }
                Task { await environment.feeds.refresh(.allFeeds, announce: true) }
            }
            .keyboardShortcut("r", modifiers: .command)
            .disabled(!bootstrap.isReady)
            Divider()
        }
    }
}

extension Scene {
    func kentoCommands(bootstrap: LibraryBootstrap) -> some Scene {
        commands { KentoCommands(bootstrap: bootstrap) }
    }
}

private extension LibraryBootstrap {
    var isReady: Bool {
        if case .ready = state { return true }
        return false
    }
}
