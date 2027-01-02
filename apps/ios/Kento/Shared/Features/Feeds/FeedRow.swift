import KentoKit
import SwiftUI

/// One feed in the feed list: its title and its health in words (FR-015,
/// contracts/feeds-ui.md "Feed list"). A failing feed shows a symbol and the
/// word "Failing", never colour alone (N-07).
struct FeedRow: View {
    let feed: FeedSubscription

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(feed.title)
                .font(.body)
            health
                .font(.subheadline)
                .foregroundStyle(.secondary)
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder private var health: some View {
        switch feed.health {
        case .ok:
            Text(feed.lastSuccessDate.map { "Updated \(FeedRefresher.relative($0))" } ?? "Updated")
        case .neverUpdated:
            Text("Not updated yet")
        case .failing:
            Label("Failing", systemImage: "exclamationmark.triangle")
                .fontWeight(.semibold)
                .foregroundStyle(.red)
            if let reason = feed.lastError {
                Text(reason)
            }
            Text(feed.lastSuccessDate.map { "Last updated \(FeedRefresher.relative($0))" } ?? "Never updated")
        }
    }
}

/// The actions for one feed, in its context menu and swipe actions:
/// **Refresh**, **Copy Address**, and **Unsubscribe…** (contracts/feeds-ui.md).
struct FeedActions: View {
    let feed: FeedSubscription
    let onUnsubscribe: (FeedSubscription) -> Void

    @EnvironmentObject private var feeds: FeedRefresher

    var body: some View {
        Button {
            Task { await feeds.refresh(.oneFeed(feedId: feed.id), announce: true) }
        } label: {
            Label("Refresh", systemImage: "arrow.clockwise")
        }
        Button {
            Clipboard.copy(feed.url)
        } label: {
            Label("Copy Address", systemImage: "doc.on.doc")
        }
        Divider()
        Button(role: .destructive) {
            onUnsubscribe(feed)
        } label: {
            Label("Unsubscribe…", systemImage: "minus.circle")
        }
    }
}

extension View {
    /// Asks before unsubscribing from `feed`, in the words of
    /// contracts/feeds-ui.md, then unsubscribes.
    func unsubscribeConfirmation(
        _ feed: Binding<FeedSubscription?>,
        using feeds: FeedRefresher,
        then done: @escaping (FeedSubscription) -> Void = { _ in }
    ) -> some View {
        alert(
            feed.wrappedValue.map { "Unsubscribe from \($0.title)?" } ?? "",
            isPresented: Binding(
                get: { feed.wrappedValue != nil },
                set: { if !$0 { feed.wrappedValue = nil } }
            ),
            presenting: feed.wrappedValue
        ) { target in
            Button("Unsubscribe", role: .destructive) {
                Task {
                    await feeds.unsubscribe(target)
                    done(target)
                }
            }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("Items you've read, saved, highlighted, tagged, or filed stay in your library; unread items in the inbox from this feed are removed.")
        }
    }
}
