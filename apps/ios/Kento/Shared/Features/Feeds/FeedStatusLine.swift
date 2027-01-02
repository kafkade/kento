import SwiftUI

/// The feed list's one-line status: when feeds last updated, or that the
/// device is offline, and how many feeds couldn't update (contracts/feeds-ui.md
/// "Feedback"). It never opens a dialog.
struct FeedStatusLine: View {
    /// Opens the failing feeds; `nil` when they are already shown.
    var onShowFailing: (() -> Void)?

    @EnvironmentObject private var feeds: FeedRefresher

    var body: some View {
        TimelineView(.everyMinute) { context in
            let status = feeds.statusText(now: context.date)
            HStack(spacing: 4) {
                if feeds.isRefreshing {
                    ProgressView()
                        .controlSize(.small)
                        .accessibilityLabel("Refreshing feeds")
                }
                if let status {
                    Text(status)
                        .accessibilityIdentifier("feed-status")
                }
                if let failing = feeds.failingText {
                    if status != nil {
                        Text("·").accessibilityHidden(true)
                    }
                    if let onShowFailing {
                        Button(action: onShowFailing) {
                            HStack(spacing: 2) {
                                Text(failing).fontWeight(.semibold)
                                Image(systemName: "chevron.forward")
                                    .imageScale(.small)
                                    .accessibilityHidden(true)
                            }
                        }
                        .buttonStyle(.plain)
                        .accessibilityHint("Shows the feeds that couldn't update")
                    } else {
                        Text(failing).fontWeight(.semibold)
                    }
                }
            }
            .font(.footnote)
            .foregroundStyle(.secondary)
            .lineLimit(2)
        }
    }
}
