import KentoKit
import SwiftUI

/// The iPhone feed list, pushed from the Inbox's **Feeds** button (PD-1): the
/// shared ``FeedListView`` with **+** to subscribe in a sheet.
struct FeedListScreen: View {
    let failingOnly: Bool
    /// Pushes a feed's items on the Inbox's navigation stack.
    let showFeed: (FeedRoute) -> Void

    @EnvironmentObject private var feeds: FeedRefresher
    @State private var subscribing = false

    var body: some View {
        FeedListView(failingOnly: failingOnly, onSubscribe: { subscribing = true })
            .navigationTitle("Feeds")
            .toolbar {
                ToolbarItem(placement: .topBarTrailing) {
                    Button {
                        subscribing = true
                    } label: {
                        Label("Subscribe", systemImage: "plus")
                    }
                }
            }
            .sheet(isPresented: $subscribing) {
                SubscribeForm { feedID in
                    let title = feeds.subscriptions.first { $0.id == feedID }?.title ?? "Feed"
                    showFeed(.feed(id: feedID, title: title))
                }
                .environmentObject(feeds)
            }
    }
}
