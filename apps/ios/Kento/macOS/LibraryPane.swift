import KentoKit
import SwiftUI

/// The list for one sidebar place beside the reader for the selected item.
/// Searching from the toolbar searches the whole library.
struct LibraryPane: View {
    let place: LibraryPlace

    @EnvironmentObject private var environment: AppEnvironment
    @EnvironmentObject private var feeds: FeedRefresher
    @State private var items: [ContentItem] = []
    @State private var selection: String?
    @State private var query = ""

    private var library: Library { environment.library }
    private var trimmedQuery: String { query.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        HSplitView {
            list
                .frame(minWidth: 260, idealWidth: 340, maxWidth: 520)
            reader
                .frame(minWidth: 380, maxWidth: .infinity, maxHeight: .infinity)
        }
        .navigationTitle(title)
        .navigationSubtitle(subtitle)
        .searchable(text: $query, prompt: "Search library")
        .onAppear(perform: reload)
        .onChange(of: query) { reload() }
        .onReceive(NotificationCenter.default.publisher(for: .kentoLibraryDidChange)) { _ in
            reload()
        }
    }

    @ViewBuilder private var list: some View {
        if items.isEmpty {
            ContentUnavailableView(
                trimmedQuery.isEmpty ? title : "No Results",
                systemImage: trimmedQuery.isEmpty ? place.systemImage : "magnifyingglass",
                description: Text(trimmedQuery.isEmpty ? place.emptyMessage : "Nothing matches “\(trimmedQuery)”.")
            )
        } else {
            List(items, selection: $selection) { item in
                ItemRow(item: item)
                    .tag(item.id)
                    .contextMenu { triageMenu(for: item) }
            }
        }
    }

    /// The feed this pane lists, when it lists one.
    private var feed: FeedSubscription? {
        guard case let .feed(id) = place else { return nil }
        return feeds.subscriptions.first { $0.id == id }
    }

    private var title: String { feed?.title ?? place.title }

    /// For a feed, its health in words, under the title (PD-1 mockup).
    private var subtitle: String {
        guard let feed else { return "" }
        switch feed.health {
        case .ok:
            return feed.lastSuccessDate.map { "Updated \(FeedRefresher.relative($0))" } ?? ""
        case .neverUpdated:
            return "Not updated yet"
        case .failing:
            return ["Failing", feed.lastError].compactMap { $0 }.joined(separator: ": ")
        }
    }

    @ViewBuilder private var reader: some View {
        if let selection {
            NavigationStack {
                DetailView(library: library, itemID: selection)
            }
            .id(selection)
        } else {
            ContentUnavailableView("Select an item to read", systemImage: "doc.text")
        }
    }

    @ViewBuilder private func triageMenu(for item: ContentItem) -> some View {
        ForEach([TriageAction.readToggle(for: item), .saveForLater, .archive]) { action in
            Button {
                perform(action, on: item)
            } label: {
                Label(action.label, systemImage: action.systemImage)
            }
        }
    }

    private func perform(_ action: TriageAction, on item: ContentItem) {
        do {
            try action.apply(to: item.id, using: library)
            reload()
        } catch {
            print("[triage] \(action.label) failed for \(item.id): \(error)")
        }
    }

    private func reload() {
        items = trimmedQuery.isEmpty ? place.items(in: library) : library.search(query: trimmedQuery)
        if let selection, !items.contains(where: { $0.id == selection }) {
            self.selection = nil
        }
    }
}
