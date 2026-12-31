import KentoKit
import SwiftUI

/// kento on Mac: a sidebar of library places, then the list for the selected
/// place beside the reader. This is a first, plain layout so the Mac app works
/// (#248); its design and keyboard shortcuts come with #254 (R-13).
struct RootView: View {
    @EnvironmentObject private var environment: AppEnvironment
    @State private var place: LibraryPlace? = .inbox
    @State private var dueCount = 0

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
            }
            .navigationSplitViewColumnWidth(min: 180, ideal: 210)
        } detail: {
            switch place {
            case .review:
                ReviewView()
            case let place?:
                LibraryPane(place: place)
                    .id(place)
            case nil:
                ContentUnavailableView("Choose a place in the sidebar", systemImage: "sidebar.left")
            }
        }
        .onAppear(perform: refreshDueCount)
        .onReceive(NotificationCenter.default.publisher(for: .kentoReviewStateChanged)) { _ in
            refreshDueCount()
        }
    }

    private func refreshDueCount() {
        dueCount = Int(environment.library.reviewSummary().dueCount)
    }
}

/// A place in the Mac sidebar.
enum LibraryPlace: Hashable, Identifiable {
    case inbox, later, archive, all, review

    static let libraryPlaces: [LibraryPlace] = [.inbox, .later, .archive, .all]

    var id: Self { self }

    var title: String {
        switch self {
        case .inbox: "Inbox"
        case .later: "Later"
        case .archive: "Archive"
        case .all: "All Items"
        case .review: "Review"
        }
    }

    var systemImage: String {
        switch self {
        case .inbox: "tray"
        case .later: "clock"
        case .archive: "archivebox"
        case .all: "square.stack.3d.up"
        case .review: "brain.head.profile"
        }
    }

    /// What an empty list says.
    var emptyMessage: String {
        switch self {
        case .inbox: "Nothing to triage. Saved items land here first."
        case .later: "Nothing saved for later."
        case .archive: "Nothing archived yet."
        case .all, .review: "Your library is empty."
        }
    }

    func items(in library: Library) -> [ContentItem] {
        switch self {
        case .inbox: library.itemsWithStatus(status: .inbox)
        case .later: library.itemsWithStatus(status: .later)
        case .archive: library.itemsWithStatus(status: .archived)
        case .all, .review: library.items()
        }
    }
}
