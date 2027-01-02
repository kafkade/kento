import KentoKit
import SwiftUI

/// kento on Mac: a sidebar of library places and feeds, then the list for the
/// selected place beside the reader. This is a first, plain layout so the Mac
/// app works (#248); its design and keyboard shortcuts come with #254 (R-13).
struct RootView: View {
    @EnvironmentObject private var environment: AppEnvironment
    @EnvironmentObject private var feeds: FeedRefresher
    @State private var place: LibraryPlace? = .inbox
    @State private var dueCount = 0
    @State private var subscribing = false
    @State private var pendingUnsubscribe: FeedSubscription?

    var body: some View {
        NavigationSplitView {
            List(selection: $place) {
                Section("Library") {
                    ForEach(LibraryPlace.libraryPlaces) { place in
                        Label(place.title, systemImage: place.systemImage)
                            .tag(place)
                    }
                }
                Section {
                    Label(LibraryPlace.review.title, systemImage: LibraryPlace.review.systemImage)
                        .badge(dueCount)
                        .tag(LibraryPlace.review)
                }
                feedsSection
            }
            .navigationSplitViewColumnWidth(min: 180, ideal: 210)
        } detail: {
            switch place {
            case .review:
                ReviewView()
            case .allFeeds:
                NavigationStack {
                    FeedListView(onSubscribe: { subscribing = true }, onOpen: { place = .feed($0.id) })
                        .navigationTitle(LibraryPlace.allFeeds.title)
                }
            case let place?:
                LibraryPane(place: place)
                    .id(place)
            case nil:
                ContentUnavailableView("Choose a place in the sidebar", systemImage: "sidebar.left")
            }
        }
        .toolbar {
            ToolbarItemGroup(placement: .primaryAction) {
                Button {
                    Task { await feeds.refresh(.allFeeds, announce: true) }
                } label: {
                    Label("Refresh Feeds", systemImage: "arrow.clockwise")
                }
                .help("Refresh Feeds (⌘R)")
                .disabled(feeds.isRefreshing)
                Button {
                    subscribing = true
                } label: {
                    Label("Subscribe", systemImage: "plus")
                }
                .help("Subscribe to a feed")
            }
        }
        .sheet(isPresented: $subscribing) {
            SubscribeForm { feedID in place = .feed(feedID) }
                .environmentObject(feeds)
        }
        .unsubscribeConfirmation($pendingUnsubscribe, using: feeds)
        .onChange(of: feeds.subscriptions) {
            // A feed that's gone (unsubscribed, or replaced by a restore)
            // leaves its place.
            if case let .feed(id)? = place, !feeds.subscriptions.contains(where: { $0.id == id }) {
                place = .allFeeds
            }
        }
        .onAppear(perform: refreshDueCount)
        .onReceive(NotificationCenter.default.publisher(for: .kentoReviewStateChanged)) { _ in
            refreshDueCount()
        }
    }

    /// PD-1: **All Feeds**, then feeds without a folder, then the folders,
    /// whose feeds appear under them when expanded.
    @ViewBuilder private var feedsSection: some View {
        let grouping = FeedGrouping(feeds: feeds.subscriptions, folders: feeds.folders)
        Section("Feeds") {
            Label(LibraryPlace.allFeeds.title, systemImage: LibraryPlace.allFeeds.systemImage)
                .tag(LibraryPlace.allFeeds)
            ForEach(grouping.topLevel) { feed in
                SidebarFeedRow(feed: feed) { pendingUnsubscribe = $0 }
                    .tag(LibraryPlace.feed(feed.id))
            }
            ForEach(grouping.folders) { node in
                SidebarFolder(node: node) { pendingUnsubscribe = $0 }
            }
        }
    }

    private func refreshDueCount() {
        dueCount = Int(environment.library.reviewSummary().dueCount)
    }
}

/// A feed in the sidebar. A failing feed shows a warning symbol, and
/// VoiceOver reads "{title}, failing" (N-07).
private struct SidebarFeedRow: View {
    let feed: FeedSubscription
    let onUnsubscribe: (FeedSubscription) -> Void

    var body: some View {
        HStack {
            Text(feed.title)
                .lineLimit(1)
            Spacer(minLength: 4)
            if feed.health.isFailing {
                Image(systemName: "exclamationmark.triangle")
                    .foregroundStyle(.red)
                    .help("Failing")
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(feed.health.isFailing ? "\(feed.title), failing" : feed.title)
        .contextMenu {
            FeedActions(feed: feed, onUnsubscribe: onUnsubscribe)
        }
    }
}

/// A feed folder in the sidebar, expanded at first, with its feeds and the
/// folders inside it.
private struct SidebarFolder: View {
    let node: FeedFolderNode
    let onUnsubscribe: (FeedSubscription) -> Void

    @State private var expanded = true

    var body: some View {
        DisclosureGroup(isExpanded: $expanded) {
            ForEach(node.feeds) { feed in
                SidebarFeedRow(feed: feed, onUnsubscribe: onUnsubscribe)
                    .tag(LibraryPlace.feed(feed.id))
            }
            ForEach(node.children) { child in
                SidebarFolder(node: child, onUnsubscribe: onUnsubscribe)
            }
        } label: {
            Label(node.folder.name, systemImage: "folder")
        }
    }
}

/// A place in the Mac sidebar.
enum LibraryPlace: Hashable, Identifiable {
    case inbox, later, archive, all, review
    /// The feed list (spec 002, PD-1).
    case allFeeds
    /// One feed's items, by the feed's id.
    case feed(String)

    static let libraryPlaces: [LibraryPlace] = [.inbox, .later, .archive, .all]

    var id: Self { self }

    var title: String {
        switch self {
        case .inbox: "Inbox"
        case .later: "Later"
        case .archive: "Archive"
        case .all: "All Items"
        case .review: "Review"
        case .allFeeds: "All Feeds"
        case .feed: "Feed"
        }
    }

    var systemImage: String {
        switch self {
        case .inbox: "tray"
        case .later: "clock"
        case .archive: "archivebox"
        case .all: "square.stack.3d.up"
        case .review: "brain.head.profile"
        case .allFeeds, .feed: "dot.radiowaves.up.forward"
        }
    }

    /// What an empty list says.
    var emptyMessage: String {
        switch self {
        case .inbox: "Nothing to triage. Saved items land here first."
        case .later: "Nothing saved for later."
        case .archive: "Nothing archived yet."
        case .feed: "This feed hasn't brought in any items yet."
        case .all, .review, .allFeeds: "Your library is empty."
        }
    }

    func items(in library: Library) -> [ContentItem] {
        switch self {
        case .inbox: library.itemsWithStatus(status: .inbox)
        case .later: library.itemsWithStatus(status: .later)
        case .archive: library.itemsWithStatus(status: .archived)
        case .all, .review, .allFeeds: library.items()
        case let .feed(id): (try? library.itemsInFeed(feedId: id)) ?? []
        }
    }
}
