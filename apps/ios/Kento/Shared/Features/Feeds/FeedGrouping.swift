import KentoKit

/// Where the feed screens navigate (iPhone's navigation stack).
enum FeedRoute: Hashable {
    /// The feed list, or only its failing feeds.
    case list(failingOnly: Bool)
    /// One feed's items.
    case feed(id: String, title: String)
}

/// A feed folder with its feeds and the folders inside it (data-model.md
/// `Feed.folder_id`).
struct FeedFolderNode: Identifiable {
    let folder: FeedFolderView
    let feeds: [FeedSubscription]
    let children: [FeedFolderNode]

    var id: String { folder.id }

    /// Whether this folder, or one inside it, holds a feed.
    var isEmpty: Bool { feeds.isEmpty && children.allSatisfy(\.isEmpty) }
}

/// Feeds arranged for the feed list and the Mac sidebar: feeds without a
/// folder first, then the folders, each group sorted by title (FR-007).
struct FeedGrouping {
    /// Feeds without a folder (or whose folder is gone).
    let topLevel: [FeedSubscription]
    /// Folders holding at least one of the feeds, nested, by name.
    let folders: [FeedFolderNode]

    init(feeds: [FeedSubscription], folders: [FeedFolderView]) {
        let known = Set(folders.map(\.id))
        let byFolder = Dictionary(grouping: feeds.filter { $0.folderId.map(known.contains) ?? false }) { $0.folderId! }
        let childrenOf = Dictionary(grouping: folders) { folder in
            folder.parentId.flatMap { known.contains($0) ? $0 : nil } ?? ""
        }

        func nodes(under parent: String, seen: Set<String>) -> [FeedFolderNode] {
            (childrenOf[parent] ?? [])
                .filter { !seen.contains($0.id) }
                .sorted { $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedAscending }
                .map { folder in
                    FeedFolderNode(
                        folder: folder,
                        feeds: Self.sorted(byFolder[folder.id] ?? []),
                        children: nodes(under: folder.id, seen: seen.union([folder.id]))
                    )
                }
                .filter { !$0.isEmpty }
        }

        topLevel = Self.sorted(feeds.filter { !($0.folderId.map(known.contains) ?? false) })
        self.folders = nodes(under: "", seen: [])
    }

    /// The folders depth first, each with its path ("Tech › Rust"), for a flat
    /// list of sections. Folders without feeds of their own are left out.
    var flattened: [(title: String, node: FeedFolderNode)] {
        func walk(_ nodes: [FeedFolderNode], prefix: String) -> [(title: String, node: FeedFolderNode)] {
            nodes.flatMap { node -> [(title: String, node: FeedFolderNode)] in
                let title = prefix.isEmpty ? node.folder.name : "\(prefix) › \(node.folder.name)"
                let own = node.feeds.isEmpty ? [] : [(title: title, node: node)]
                return own + walk(node.children, prefix: title)
            }
        }
        return walk(folders, prefix: "")
    }

    private static func sorted(_ feeds: [FeedSubscription]) -> [FeedSubscription] {
        feeds.sorted { $0.title.localizedCaseInsensitiveCompare($1.title) == .orderedAscending }
    }
}
