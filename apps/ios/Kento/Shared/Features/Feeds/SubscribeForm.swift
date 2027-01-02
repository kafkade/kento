import KentoKit
import SwiftUI

/// Subscribes to a feed by its address or a website's (FR-001 to FR-005,
/// contracts/feeds-ui.md "Subscribe flow"). Outcomes show inline, never as
/// alerts, and the address stays editable. A sheet on both platforms.
struct SubscribeForm: View {
    /// Shows a feed the reader already follows (**Show Feed**).
    let onShowFeed: (String) -> Void

    @EnvironmentObject private var feeds: FeedRefresher
    @Environment(\.dismiss) private var dismiss

    @State private var address = ""
    @State private var working = false
    @State private var problem: Problem?
    @State private var candidates: [FeedCandidate] = []
    @State private var choosing = false
    @State private var closed = false
    @FocusState private var addressFocused: Bool

    /// What went wrong, in the contract's words.
    enum Problem: Equatable {
        case message(String)
        case alreadySubscribed(feedID: String, title: String)
    }

    private var trimmedAddress: String {
        address.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    HStack {
                        TextField("Feed or website address", text: $address)
                            .webAddressEntry()
                            .focused($addressFocused)
                            .disabled(working)
                            .onSubmit(subscribe)
                            .accessibilityLabel("Feed or website address")
                            .accessibilityIdentifier("subscribe-address")
                        PasteButton(payloadType: String.self) { strings in
                            guard let pasted = strings.first else { return }
                            Task { @MainActor in
                                address = pasted.trimmingCharacters(in: .whitespacesAndNewlines)
                            }
                        }
                        .labelStyle(.titleOnly)
                        .disabled(working)
                    }
                    if working {
                        HStack(spacing: 8) {
                            ProgressView()
                            Text("Looking for the feed…")
                                .foregroundStyle(.secondary)
                        }
                        .accessibilityElement(children: .combine)
                    }
                    if let problem {
                        problemView(problem)
                    }
                }
            }
            .formStyle(.grouped)
            .navigationTitle("Subscribe to a feed")
            .inlineNavigationTitle()
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") {
                        closed = true
                        dismiss()
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Subscribe", action: subscribe)
                        .disabled(trimmedAddress.isEmpty || working)
                }
            }
            .navigationDestination(isPresented: $choosing) {
                CandidatePicker(candidates: candidates) { url in
                    choosing = false
                    address = url
                    subscribe()
                }
            }
            .onAppear { addressFocused = true }
        }
        .macSheetWidth(460)
    }

    @ViewBuilder private func problemView(_ problem: Problem) -> some View {
        switch problem {
        case let .message(text):
            Label(text, systemImage: "exclamationmark.triangle")
                .font(.footnote)
                .foregroundStyle(.red)
                .accessibilityElement(children: .combine)
                .accessibilityIdentifier("subscribe-problem")
        case let .alreadySubscribed(feedID, title):
            HStack {
                Text("You already follow \(title).")
                    .font(.footnote)
                    .accessibilityIdentifier("subscribe-problem")
                Spacer()
                Button("Show Feed") {
                    closed = true
                    dismiss()
                    onShowFeed(feedID)
                }
            }
        }
    }

    private func subscribe() {
        let address = trimmedAddress
        guard !address.isEmpty, !working else { return }
        working = true
        problem = nil
        Task {
            do {
                switch try await feeds.subscribe(address: address) {
                case .subscribed:
                    if !closed {
                        closed = true
                        dismiss()
                    }
                case let .chooseFeed(found):
                    candidates = found
                    choosing = true
                }
            } catch {
                problem = Self.problem(for: error)
            }
            working = false
        }
    }

    /// The inline message for a failed subscribe (contracts/feeds-ui.md,
    /// step 3).
    static func problem(for error: Error) -> Problem {
        switch error {
        case let SubscribeError.AlreadySubscribed(feedID, title):
            .alreadySubscribed(feedID: feedID, title: title)
        case SubscribeError.Offline:
            .message("kento needs a connection to subscribe.")
        case SubscribeError.NoFeedFound:
            .message("kento didn't find a feed at this address.")
        case let SubscribeError.InvalidAddress(message),
             let SubscribeError.Unreachable(message),
             let SubscribeError.HttpStatus(_, message),
             let SubscribeError.NotAFeed(message),
             let SubscribeError.TooLarge(message),
             let SubscribeError.Storage(message):
            .message(message)
        default:
            .message(error.localizedDescription)
        }
    }
}
