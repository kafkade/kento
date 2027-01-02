import XCTest

/// Spec 002 on Mac (contracts/feeds-ui.md "UI checks"): subscribe from the
/// toolbar, ⌘R refreshes, and unsubscribe from a feed's context menu. The
/// feeds come from ``FixtureFeedServer`` on localhost. Don't use the keyboard
/// or mouse while these run.
final class FeedsMacUITests: XCTestCase {
    private var app: XCUIApplication!
    private var server: FixtureFeedServer!

    override func setUpWithError() throws {
        try super.setUpWithError()
        continueAfterFailure = false
        server = try FixtureFeedServer()
        app = XCUIApplication()
        app.launchArguments = ["-KentoUITestReset", "YES", "-ApplePersistenceIgnoreState", "YES"]
        app.launch()
        XCTAssertTrue(app.windows.firstMatch.waitForExistence(timeout: 15), "main window")
    }

    override func tearDown() {
        app?.terminate()
        server?.stop()
        server = nil
        super.tearDown()
    }

    /// FR-001, SC-001: subscribe from the toolbar; the feed joins the sidebar,
    /// and choosing it lists its items.
    func testSubscribe() throws {
        try server.serveFixture("rss-30.xml", at: "/rss.xml")
        XCTAssertTrue(app.outlines.staticTexts["All Feeds"].waitForExistence(timeout: 5), "Feeds section")

        let started = Date()
        subscribe(server.url("/rss.xml"))
        let feed = sidebarFeed("Fixture RSS")
        XCTAssertTrue(feed.waitForExistence(timeout: 15), "feed in the sidebar")
        let seconds = Date().timeIntervalSince(started)
        print("[SC-001] Mac subscribe to a fixture feed took \(String(format: "%.1f", seconds)) s")
        XCTAssertLessThan(seconds, 10, "SC-001")

        feed.click()
        XCTAssertTrue(itemRow(containing: "Post 30").waitForExistence(timeout: 10), "the feed's items")
        keep("Mac: a feed's items")

        app.outlines.staticTexts["All Feeds"].click()
        XCTAssertTrue(app.staticTexts["feed-status"].waitForExistence(timeout: 5), "All Feeds' status line")
        keep("Mac: all feeds")
    }

    /// FR-008: ⌘R refreshes the feeds; a new entry appears once.
    func testRefreshCommand() throws {
        let atom = String(decoding: try FixtureFeedServer.fixture("atom.xml"), as: UTF8.self)
        server.serve(atom, at: "/atom.xml", contentType: "application/atom+xml")
        subscribe(server.url("/atom.xml"))
        let feed = sidebarFeed("Fixture Atom")
        XCTAssertTrue(feed.waitForExistence(timeout: 15))
        feed.click()
        XCTAssertTrue(itemRow(containing: "Atom three").waitForExistence(timeout: 10))

        let entry = """
          <entry>
            <title>Atom four</title>
            <link href="https://atom.example.com/4" rel="alternate"/>
            <id>atom-4</id>
            <published>2026-12-04T10:00:00Z</published>
            <updated>2026-12-04T10:00:00Z</updated>
          </entry>
          <entry>
        """
        let updated = atom.replacingOccurrences(of: "  <entry>", with: entry, options: [], range: atom.range(of: "  <entry>"))
        server.serve(updated, at: "/atom.xml", contentType: "application/atom+xml")

        app.typeKey("r", modifierFlags: .command)
        let fourth = itemRow(containing: "Atom four")
        XCTAssertTrue(fourth.waitForExistence(timeout: 15), "the new entry after ⌘R")
        keep("Mac: after refresh")

        app.typeKey("r", modifierFlags: .command)
        sleep(3)
        XCTAssertEqual(
            app.staticTexts.matching(NSPredicate(format: "value == %@", "Atom four")).count, 1,
            "added once (SC-004)"
        )
        XCTAssertGreaterThanOrEqual(server.requestedPaths.filter { $0 == "/atom.xml" }.count, 3, "subscribe, then two refreshes")
    }

    /// FR-006: unsubscribe from the sidebar's context menu, after the
    /// confirmation.
    func testUnsubscribe() throws {
        try server.serveFixture("atom.xml", at: "/atom.xml")
        subscribe(server.url("/atom.xml"))
        let feed = sidebarFeed("Fixture Atom")
        XCTAssertTrue(feed.waitForExistence(timeout: 15))

        feed.rightClick()
        app.menuItems["Unsubscribe…"].click()
        XCTAssertTrue(app.staticTexts["Unsubscribe from Fixture Atom?"].waitForExistence(timeout: 5), "confirmation")
        keep("Mac: unsubscribe confirmation")
        app.buttons["Unsubscribe"].click()

        let gone = NSPredicate(format: "exists == false")
        expectation(for: gone, evaluatedWith: feed)
        waitForExpectations(timeout: 10)
        XCTAssertTrue(app.outlines.staticTexts["All Feeds"].exists)
    }

    // MARK: - Steps

    private func subscribe(_ address: String) {
        app.toolbars.buttons["Subscribe"].click()
        let field = app.sheets.textFields["subscribe-address"]
        XCTAssertTrue(field.waitForExistence(timeout: 5), "subscribe sheet")
        field.click()
        field.typeText(address)
        app.sheets.buttons["Subscribe"].click()
    }

    private func sidebarFeed(_ title: String) -> XCUIElement {
        app.outlines.descendants(matching: .any).matching(NSPredicate(format: "label == %@", title)).firstMatch
    }

    /// An item's title in the middle column (Mac text carries its words in
    /// `value`).
    private func itemRow(containing text: String) -> XCUIElement {
        app.staticTexts.matching(NSPredicate(format: "value == %@", text)).firstMatch
    }

    private func keep(_ name: String) {
        let attachment = XCTAttachment(screenshot: app.windows.firstMatch.screenshot())
        attachment.name = name
        attachment.lifetime = .keepAlways
        add(attachment)
    }
}
