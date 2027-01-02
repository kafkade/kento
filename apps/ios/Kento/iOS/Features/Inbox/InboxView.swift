import SwiftUI
import KentoKit

/// Read/unread filter for the inbox list.
enum ReadFilter: String, CaseIterable, Identifiable {
    case all = "All"
    case unread = "Unread"
    case read = "Read"

    var id: String { rawValue }

    var systemImage: String {
        switch self {
        case .all: return "circle.lefthalf.filled"
        case .unread: return "circle.fill"
        case .read: return "checkmark.circle"
        }
    }

    func matches(_ item: ContentItem) -> Bool {
        switch self {
        case .all: return true
        case .unread: return !item.isRead
        case .read: return item.isRead
        }
    }
}

/// The inbox tab: newly-captured items awaiting triage, the app's primary
/// landing screen. Supports status, feed/source, and read/unread filtering, and
/// per-row swipe actions (mark read/unread, save for later, archive) that mutate
/// the Rust core and refresh in place. Tapping a row opens it in the reader.
struct InboxView: View {
    @EnvironmentObject private var environment: AppEnvironment
    @EnvironmentObject private var feeds: FeedRefresher

    @State private var path = NavigationPath()
    @State private var items: [ContentItem] = []
    @State private var statusFilter: StatusFilter = .status(.inbox)
    @State private var sourceFilter: String?
    @State private var readFilter: ReadFilter = .all
    @State private var showingSettings = false

    private var library: Library { environment.library }

    var body: some View {
        NavigationStack(path: $path) {
            Group {
                if items.isEmpty {
                    // In a scroll view, so pull to refresh works on an empty inbox.
                    ScrollView {
                        ContentUnavailableView(
                            "Inbox zero",
                            systemImage: "tray",
                            description: Text(emptyDescription)
                        )
                        .containerRelativeFrame(.vertical)
                    }
                } else {
                    list
                }
            }
            .refreshable {
                await feeds.refresh(.allFeeds, announce: true)
            }
            .safeAreaInset(edge: .top, spacing: 0) {
                failingFeedsLine
            }
            .navigationTitle("Inbox")
            .navigationDestination(for: ContentItem.self) { item in
                DetailView(library: library, itemID: item.id)
            }
            .navigationDestination(for: FeedRoute.self) { route in
                switch route {
                case let .list(failingOnly):
                    FeedListScreen(failingOnly: failingOnly) { path.append($0) }
                case let .feed(id, title):
                    FeedItemsView(feedID: id, title: title)
                }
            }
            .toolbar {
                settingsButton
                feedsButton
                filterMenu
            }
            .sheet(isPresented: $showingSettings) {
                SettingsView(environment: environment)
            }
        }
        .onAppear(perform: reload)
        .onChange(of: statusFilter) { reload() }
        .onChange(of: sourceFilter) { reload() }
        .onChange(of: readFilter) { reload() }
        .onReceive(NotificationCenter.default.publisher(for: .kentoLibraryDidChange)) { _ in
            reload()
        }
    }

    private var settingsButton: some ToolbarContent {
        ToolbarItem(placement: .topBarLeading) {
            Button {
                showingSettings = true
            } label: {
                Label("Settings", systemImage: "gearshape")
            }
        }
    }

    /// PD-1: an icon-only button beside Filter that opens the feed list.
    private var feedsButton: some ToolbarContent {
        ToolbarItem(placement: .topBarTrailing) {
            Button {
                path.append(FeedRoute.list(failingOnly: false))
            } label: {
                Label("Feeds", systemImage: "dot.radiowaves.up.forward")
            }
        }
    }

    /// "1 feed couldn't update" under the title, only while a feed is failing;
    /// it opens the failing feeds (contracts/feeds-ui.md "Placement").
    @ViewBuilder private var failingFeedsLine: some View {
        if let text = feeds.failingText {
            Button {
                path.append(FeedRoute.list(failingOnly: true))
            } label: {
                HStack(spacing: 4) {
                    Label(text, systemImage: "exclamationmark.triangle")
                    Image(systemName: "chevron.forward")
                        .imageScale(.small)
                        .accessibilityHidden(true)
                }
                .font(.footnote)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal)
                .padding(.vertical, 6)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .foregroundStyle(.secondary)
            .background(.bar)
            .accessibilityHint("Shows the feeds that couldn't update")
        }
    }

    private var list: some View {
        List {
            Section {
                ForEach(items) { item in
                    NavigationLink(value: item) {
                        ItemRow(item: item)
                    }
                    .swipeActions(edge: .leading, allowsFullSwipe: true) {
                        let toggle = TriageAction.readToggle(for: item)
                        Button {
                            perform(toggle, on: item)
                        } label: {
                            Label(toggle.label, systemImage: toggle.systemImage)
                        }
                        .tint(toggle.tint)
                    }
                    .swipeActions(edge: .trailing, allowsFullSwipe: true) {
                        Button {
                            perform(.archive, on: item)
                        } label: {
                            Label(TriageAction.archive.label, systemImage: TriageAction.archive.systemImage)
                        }
                        .tint(TriageAction.archive.tint)

                        Button {
                            perform(.saveForLater, on: item)
                        } label: {
                            Label(TriageAction.saveForLater.label, systemImage: TriageAction.saveForLater.systemImage)
                        }
                        .tint(TriageAction.saveForLater.tint)
                    }
                }
            } footer: {
                Text("\(items.count) item(s) · kento-core \(environment.coreVersion) via UniFFI")
                    .font(.footnote)
            }
        }
        .listStyle(.plain)
    }

    private var filterMenu: some ToolbarContent {
        ToolbarItem(placement: .topBarTrailing) {
            Menu {
                Picker("Status", selection: $statusFilter) {
                    ForEach(StatusFilter.allCases) { option in
                        Label(option.label, systemImage: option.systemImage).tag(option)
                    }
                }

                Picker("Read", selection: $readFilter) {
                    ForEach(ReadFilter.allCases) { option in
                        Label(option.rawValue, systemImage: option.systemImage).tag(option)
                    }
                }

                let sources = library.sources()
                if !sources.isEmpty {
                    Picker("Feed", selection: $sourceFilter) {
                        Label("All Feeds", systemImage: "dot.radiowaves.up.forward")
                            .tag(String?.none)
                        ForEach(sources, id: \.self) { source in
                            Text(source).tag(String?.some(source))
                        }
                    }
                }
            } label: {
                Label(
                    "Filter",
                    systemImage: filtersActive
                        ? "line.3.horizontal.decrease.circle.fill"
                        : "line.3.horizontal.decrease.circle"
                )
            }
        }
    }

    private var filtersActive: Bool {
        statusFilter != .status(.inbox) || sourceFilter != nil || readFilter != .all
    }

    private var emptyDescription: String {
        filtersActive
            ? "No items match the current filters."
            : "Nothing to triage. Saved items land here first."
    }

    /// Reloads the visible list from the core, applying the status filter in
    /// Rust and the feed/read filters in Swift.
    private func reload() {
        let base: [ContentItem]
        switch statusFilter {
        case .all:
            base = library.items()
        case .status(let status):
            base = library.itemsWithStatus(status: status)
        }
        items = base.filter { item in
            (sourceFilter == nil || item.sourceName == sourceFilter)
                && readFilter.matches(item)
        }
    }

    /// Applies a triage action to `item` then refreshes the list.
    private func perform(_ action: TriageAction, on item: ContentItem) {
        do {
            try action.apply(to: item.id, using: library)
        } catch {
            print("[inbox] \(action.label) failed for \(item.id): \(error)")
        }
        reload()
    }
}

#Preview {
    let environment = AppEnvironment.preview()
    InboxView()
        .environmentObject(environment)
        .environmentObject(environment.feeds)
}
