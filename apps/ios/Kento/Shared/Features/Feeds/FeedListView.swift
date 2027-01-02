import KentoKit
import SwiftUI

/// The reader's feeds, grouped by folder, with each feed's health, a status
/// line, and each feed's actions (FR-007, FR-015, contracts/feeds-ui.md).
/// iPhone pushes it from the Inbox; the Mac shows it for **All Feeds**.
struct FeedListView: View {
    /// Opens the subscribe form (the empty list's **Subscribe**).
    let onSubscribe: () -> Void
    /// Opens a feed's items. When `nil`, rows push ``FeedRoute/feed(id:title:)``
    /// on the surrounding navigation stack.
    var onOpen: ((FeedSubscription) -> Void)?

    @EnvironmentObject private var feeds: FeedRefresher
    @State private var failingOnly: Bool
    @State private var pendingUnsubscribe: FeedSubscription?

    init(
        failingOnly: Bool = false,
        onSubscribe: @escaping () -> Void,
        onOpen: ((FeedSubscription) -> Void)? = nil
    ) {
        _failingOnly = State(initialValue: failingOnly)
        self.onSubscribe = onSubscribe
        self.onOpen = onOpen
    }

    private var shown: [FeedSubscription] {
        failingOnly ? feeds.failingFeeds : feeds.subscriptions
    }

    var body: some View {
        Group {
            if feeds.subscriptions.isEmpty {
                ContentUnavailableView {
                    Label("No feeds yet", systemImage: "dot.radiowaves.up.forward")
                } description: {
                    Text("Subscribe to a feed or a website, and its new items arrive in your inbox.")
                } actions: {
                    Button("Subscribe", action: onSubscribe)
                        .buttonStyle(.borderedProminent)
                }
            } else {
                list
            }
        }
        .refreshable {
            await feeds.refresh(.allFeeds, announce: true)
        }
        .unsubscribeConfirmation($pendingUnsubscribe, using: feeds)
    }

    private var list: some View {
        let grouping = FeedGrouping(feeds: shown, folders: feeds.folders)
        return List {
            Section {
                if failingOnly {
                    Button {
                        failingOnly = false
                    } label: {
                        Label("Show All Feeds", systemImage: "line.3.horizontal.decrease.circle.fill")
                    }
                }
                ForEach(grouping.topLevel) { row(for: $0) }
            } header: {
                FeedStatusLine(onShowFailing: failingOnly ? nil : { failingOnly = true })
                    .textCase(nil)
            }
            ForEach(grouping.flattened, id: \.node.id) { group in
                Section(group.title) {
                    ForEach(group.node.feeds) { row(for: $0) }
                }
            }
        }
    }

    @ViewBuilder private func row(for feed: FeedSubscription) -> some View {
        Group {
            if let onOpen {
                Button {
                    onOpen(feed)
                } label: {
                    FeedRow(feed: feed)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            } else {
                NavigationLink(value: FeedRoute.feed(id: feed.id, title: feed.title)) {
                    FeedRow(feed: feed)
                }
            }
        }
        .contextMenu {
            FeedActions(feed: feed) { pendingUnsubscribe = $0 }
        }
        .swipeActions(edge: .trailing) {
            Button {
                pendingUnsubscribe = feed
            } label: {
                Label("Unsubscribe…", systemImage: "minus.circle")
            }
            .tint(.red)
            Button {
                Task { await feeds.refresh(.oneFeed(feedId: feed.id), announce: true) }
            } label: {
                Label("Refresh", systemImage: "arrow.clockwise")
            }
            .tint(.blue)
        }
    }
}
