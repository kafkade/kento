import XCTest

/// Shared steps for the kento UI checks: launching on a fresh library, and
/// driving Settings, the Files picker, and the restore flow.
///
/// The backup files come from `scripts/ui-checks.sh`, which writes them with
/// the Rust fixtures (`crates/kento-uniffi/tests/ui_fixtures.rs`) and copies
/// them into the Simulator's Files app under On My iPhone › kento-ui-fixtures.
class KentoUITestCase: XCTestCase {
    /// The passphrase of `kento-owner-protected.kentobackup`
    /// (`common::PASSPHRASE` in the Rust fixtures).
    static let fixturePassphrase = "correct horse battery staple"

    /// The fixture folder's name in Files.
    static let fixtureFolder = "kento-ui-fixtures"

    var app: XCUIApplication!

    override func setUp() {
        super.setUp()
        continueAfterFailure = false
        app = XCUIApplication()
    }

    override func tearDown() {
        app?.terminate()
        app = nil
        super.tearDown()
    }

    // MARK: - Launching

    /// Launches kento. `reset` starts from a fresh install's empty library.
    func launch(reset: Bool = false, arguments: [String] = []) {
        app.launchArguments = (reset ? ["-KentoUITestReset", "YES"] : []) + arguments
        app.launch()
    }

    /// Stops kento and launches it again without resetting, like a person
    /// closing and reopening the app.
    func relaunch(arguments: [String] = []) {
        app.terminate()
        launch(arguments: arguments)
    }

    // MARK: - Screens

    /// Scrolls until `element` can be tapped; at large text sizes a list's lower
    /// rows aren't loaded until they're on screen.
    func reveal(_ element: XCUIElement, file: StaticString = #filePath, line: UInt = #line) {
        for _ in 0..<8 {
            if element.waitForExistence(timeout: 1), element.isHittable { return }
            app.swipeUp()
        }
        for _ in 0..<8 {
            if element.exists, element.isHittable { return }
            app.swipeDown()
        }
        XCTFail("\(element) not reachable", file: file, line: line)
    }

    func openSettings() {
        let settings = app.buttons["Settings"]
        XCTAssertTrue(settings.waitForExistence(timeout: 10), "Settings button")
        settings.tap()
        XCTAssertTrue(app.navigationBars["Settings"].waitForExistence(timeout: 5), "Settings sheet")
    }

    func closeSettings() {
        app.navigationBars["Settings"].buttons["Done"].tap()
    }

    /// The Documents count in Settings › Storage.
    func documentCount() -> Int {
        Int(labeledValue("Documents") ?? "") ?? -1
    }

    /// The value of a `LabeledContent` row, which reads "<label>, <value>",
    /// searched under `scope` (default: the whole app).
    func labeledValue(_ label: String, in scope: XCUIElement? = nil, timeout: TimeInterval = 5) -> String? {
        let prefix = "\(label), "
        let root = scope ?? app!
        let row = root.staticTexts.matching(NSPredicate(format: "label BEGINSWITH %@", prefix)).firstMatch
        guard row.waitForExistence(timeout: timeout) else { return nil }
        return String(row.label.dropFirst(prefix.count))
    }

    /// Opens the Files picker from Restore from Backup… and picks `name` (Files
    /// may hide the extension) from the fixture folder, or from `folder` (`nil`:
    /// the top of On My iPhone). `prefix` picks the first file whose name starts
    /// with `name`, for backups saved with a timestamp.
    func pickBackup(
        _ name: String,
        folder: String? = KentoUITestCase.fixtureFolder,
        prefix: Bool = false,
        fileExtension: String? = nil
    ) {
        let restore = app.buttons["Restore from Backup…"]
        reveal(restore)
        restore.tap()
        openFilesFolder(folder)
        let stem = (name as NSString).deletingPathExtension
        let file: XCUIElement
        if prefix {
            // Files names a cell "<file name>, <extension>".
            let ext = fileExtension.map { ", \($0)" } ?? ""
            file = app.cells.matching(NSPredicate(
                format: "identifier BEGINSWITH %@ AND identifier ENDSWITH %@", name, ext
            )).firstMatch
        } else {
            file = app.cells.containing(NSPredicate(format: "label == %@ OR label == %@", name, stem)).firstMatch
        }
        XCTAssertTrue(file.waitForExistence(timeout: 10), "\(name) in Files")
        file.tap()
    }

    /// In a Files picker or save sheet, goes to On My iPhone, then into
    /// `folder` (`nil`: stay at the top). Both open where they were last left,
    /// so this first checks where it is, then goes up with Back or Browse.
    func openFilesFolder(_ folder: String?) {
        let title = { (name: String) in
            self.app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "\(name), ")).firstMatch
        }
        if let folder, title(folder).waitForExistence(timeout: 3) { return }
        if folder == nil, title("On My iPhone").exists { return }

        let onMyIPhone = app.cells.containing(.staticText, identifier: "On My iPhone").firstMatch
        let back = app.buttons.matching(identifier: "BackButton").firstMatch
        let browse = app.buttons.matching(identifier: "Browse").firstMatch
        for _ in 0..<4 where !onMyIPhone.exists && !title("On My iPhone").exists {
            if back.exists, back.label == "On My iPhone" {
                back.tap()
            } else if browse.exists, browse.isHittable {
                browse.tap()
            } else if back.exists {
                back.tap()
            }
            _ = onMyIPhone.waitForExistence(timeout: 2)
        }
        if onMyIPhone.exists { onMyIPhone.tap() }
        guard let folder else {
            _ = app.cells.firstMatch.waitForExistence(timeout: 5)
            return
        }
        let cell = app.cells.containing(.staticText, identifier: folder).firstMatch
        XCTAssertTrue(cell.waitForExistence(timeout: 10), "\(folder) in Files")
        cell.tap()
        XCTAssertTrue(title(folder).waitForExistence(timeout: 5), "inside \(folder)")
    }

    /// The restore preview sheet's title, and its list of counts.
    var restorePreview: XCUIElement { app.navigationBars["Restore Backup?"] }
    var restorePreviewCounts: XCUIElement { app.descendants(matching: .any)["restore-preview"].firstMatch }

    /// Picks `name`, waits for the preview, and confirms with Replace Library.
    func restore(_ name: String, passphrase: String? = nil) {
        pickBackup(name)
        if let passphrase { enterPassphrase(passphrase) }
        XCTAssertTrue(restorePreview.waitForExistence(timeout: 20), "restore preview for \(name)")
        app.buttons["Replace Library"].tap()
        dismissAlert(titled: "Restore Complete")
    }

    func enterPassphrase(_ passphrase: String) {
        let alert = app.alerts.firstMatch
        XCTAssertTrue(alert.waitForExistence(timeout: 10), "passphrase prompt")
        let field = alert.secureTextFields.firstMatch
        field.tap()
        field.typeText(passphrase)
        alert.buttons["Restore"].tap()
    }

    /// Waits for an alert titled `title`, returns its message, and taps OK.
    @discardableResult
    func dismissAlert(titled title: String, timeout: TimeInterval = 30) -> String {
        let alert = app.alerts[title]
        XCTAssertTrue(alert.waitForExistence(timeout: timeout), "alert \(title)")
        let message = alert.staticTexts.allElementsBoundByIndex.map(\.label).filter { $0 != title }.joined(separator: " ")
        alert.buttons["OK"].tap()
        return message
    }

    /// Keeps a screenshot of the current screen in the test results.
    func keepScreenshot(_ name: String) {
        let attachment = XCTAttachment(screenshot: app.screenshot())
        attachment.name = name
        attachment.lifetime = .keepAlways
        add(attachment)
    }

    // MARK: - Inbox

    /// Rows in the Inbox list whose text contains `text`.
    func inboxRows(containing text: String) -> XCUIElementQuery {
        app.cells.containing(NSPredicate(format: "label CONTAINS %@", text))
    }
}
