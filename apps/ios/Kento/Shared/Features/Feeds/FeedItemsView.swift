import KentoKit
import SwiftUI

/// One feed's items, newest first, in any status (`Library.itemsInFeed`), with
/// the inbox's rows and triage actions (PD-1: tapping a feed shows its items).
/// Rows push the reader on the surrounding navigation stack.
struct FeedItemsView: View {
    let feedID: String
    let title: String

    @EnvironmentObject private var environment: AppEnvironment
    @EnvironmentObject private var feeds: FeedRefresher
    @State private var items: [ContentItem] = []

    private var library: Library { environment.library }

    var body: some View {
        List {
            ForEach(items) { item in
                NavigationLink(value: item) {
                    ItemRow(item: item)
                }
                .swipeActions(edge: .leading, allowsFullSwipe: true) {
                    let toggle = TriageAction.readToggle(for: item)
                    actionButton(toggle, on: item)
                }
                .swipeActions(edge: .trailing, allowsFullSwipe: true) {
                    actionButton(.archive, on: item)
                    actionButton(.saveForLater, on: item)
                }
                .contextMenu {
                    ForEach([TriageAction.readToggle(for: item), .saveForLater, .archive]) { action in
                        actionButton(action, on: item)
                    }
                }
            }
        }
        .listStyle(.plain)
        .overlay {
            if items.isEmpty {
                ContentUnavailableView(
                    title,
                    systemImage: "dot.radiowaves.up.forward",
                    description: Text("This feed hasn't brought in any items yet.")
                )
            }
        }
        .navigationTitle(title)
        .refreshable {
            await feeds.refresh(.oneFeed(feedId: feedID), announce: true)
        }
        .onAppear(perform: reload)
        .onReceive(NotificationCenter.default.publisher(for: .kentoLibraryDidChange)) { _ in
            reload()
        }
    }

    private func actionButton(_ action: TriageAction, on item: ContentItem) -> some View {
        Button {
            perform(action, on: item)
        } label: {
            Label(action.label, systemImage: action.systemImage)
        }
        .tint(action.tint)
    }

    private func reload() {
        do {
            items = try library.itemsInFeed(feedId: feedID)
        } catch {
            // The feed was unsubscribed or the library was replaced.
            items = []
        }
    }

    private func perform(_ action: TriageAction, on item: ContentItem) {
        do {
            try action.apply(to: item.id, using: library)
        } catch {
            print("[feeds] \(action.label) failed for \(item.id): \(error)")
        }
        reload()
    }
}
