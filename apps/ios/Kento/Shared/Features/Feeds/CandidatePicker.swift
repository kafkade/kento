import KentoKit
import SwiftUI

/// The feeds a page lists, when there are several (FR-002, story 3). A feed
/// the reader already follows is marked "Subscribed" and can't be chosen.
struct CandidatePicker: View {
    let candidates: [FeedCandidate]
    /// Subscribes to the chosen feed's address.
    let onChoose: (String) -> Void

    var body: some View {
        Form {
            Section {
                ForEach(candidates) { candidate in
                    let followed = candidate.subscribedFeedId != nil
                    Button {
                        onChoose(candidate.url)
                    } label: {
                        HStack {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(candidate.title ?? candidate.url)
                                    .foregroundStyle(followed ? .secondary : .primary)
                                Text(candidate.url)
                                    .font(.footnote)
                                    .foregroundStyle(.secondary)
                            }
                            Spacer()
                            if followed {
                                Text("Subscribed")
                                    .font(.footnote)
                                    .foregroundStyle(.secondary)
                            }
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .disabled(followed)
                    .accessibilityElement(children: .combine)
                    .accessibilityLabel(label(for: candidate))
                }
            } header: {
                Text("This site has \(candidates.count) feeds")
            } footer: {
                Text("Choose one to subscribe to it.")
            }
        }
        .formStyle(.grouped)
        .navigationTitle("Choose a Feed")
        .inlineNavigationTitle()
    }

    private func label(for candidate: FeedCandidate) -> String {
        let name = candidate.title ?? candidate.url
        return candidate.subscribedFeedId == nil ? name : "\(name), Subscribed"
    }
}
