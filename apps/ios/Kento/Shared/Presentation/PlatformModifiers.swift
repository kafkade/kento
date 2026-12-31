import SwiftUI

/// Modifiers that exist on one platform only, so views shared by iPhone and Mac
/// can ask for them without `#if` at every call site. On Mac they do nothing.
extension View {
    /// A small title in the bar (iPhone); Mac windows and sheets title this way
    /// already.
    func inlineNavigationTitle() -> some View {
        #if os(iOS)
        navigationBarTitleDisplayMode(.inline)
        #else
        self
        #endif
    }

    /// Turns off automatic capitalization for names such as tags (iPhone's
    /// keyboard); Mac text fields don't capitalize.
    func noAutocapitalization() -> some View {
        #if os(iOS)
        textInputAutocapitalization(.never)
        #else
        self
        #endif
    }
}
