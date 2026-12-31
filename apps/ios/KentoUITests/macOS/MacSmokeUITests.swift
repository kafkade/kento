import XCTest

/// Smoke checks of the Mac app (#248): it opens an empty library in its own
/// sidebar layout, and the Settings window opens with ⌘,. Screenshots go into
/// the test results. Don't use the keyboard or mouse while these run.
final class MacSmokeUITests: XCTestCase {
    private var app: XCUIApplication!

    override func setUp() {
        super.setUp()
        continueAfterFailure = false
        app = XCUIApplication()
        app.launchArguments = ["-KentoUITestReset", "YES", "-ApplePersistenceIgnoreState", "YES"]
        app.launch()
    }

    override func tearDown() {
        app.terminate()
        super.tearDown()
    }

    func testSidebarLayoutAndSettingsWindow() {
        let window = app.windows.firstMatch
        XCTAssertTrue(window.waitForExistence(timeout: 15), "main window")

        for place in ["Inbox", "Later", "Archive", "All Items", "Review"] {
            XCTAssertTrue(app.outlines.staticTexts[place].waitForExistence(timeout: 5), "sidebar: \(place)")
        }
        XCTAssertTrue(app.staticTexts["Nothing to triage. Saved items land here first."].exists, "empty inbox")
        keep("Mac: inbox", window)

        app.outlines.staticTexts["Review"].click()
        keep("Mac: review", window)
        app.outlines.staticTexts["Archive"].click()
        XCTAssertTrue(app.staticTexts["Nothing archived yet."].waitForExistence(timeout: 5))

        app.typeKey(",", modifierFlags: .command)
        XCTAssertTrue(app.buttons["Back Up Library…"].waitForExistence(timeout: 10), "Settings window")
        XCTAssertTrue(app.buttons["Restore from Backup…"].exists)
        XCTAssertTrue(app.staticTexts["Documents"].exists || app.staticTexts["Documents, 0"].exists)
        keep("Mac: settings", app.windows.containing(.button, identifier: "Back Up Library…").firstMatch)
    }

    /// Keeps a screenshot of one kento window (not the whole screen, which may
    /// show other apps).
    private func keep(_ name: String, _ window: XCUIElement) {
        let attachment = XCTAttachment(screenshot: window.screenshot())
        attachment.name = name
        attachment.lifetime = .keepAlways
        add(attachment)
    }
}
