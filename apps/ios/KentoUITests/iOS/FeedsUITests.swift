import XCTest

/// Spec 002 on iPhone (contracts/feeds-ui.md "UI checks"): subscribe by feed
/// and by site address, the offline message, a failing feed's reason in
/// words, and unsubscribe keeping what the reader acted on. The feeds come
/// from ``FixtureFeedServer`` on localhost; no launch argument is needed.
final class FeedsUITests: KentoUITestCase {
    private var server: FixtureFeedServer!

    override func setUpWithError() throws {
        try super.setUpWithError()
        server = try FixtureFeedServer()
    }

    override func tearDown() {
        server?.stop()
        server = nil
        super.tearDown()
    }

    /// FR-001, SC-001: a feed address adds the feed and its newest 20 items,
    /// which stay after a relaunch with the server gone.
    func testSubscribeByFeedAddress() throws {
        try server.serveFixture("rss-30.xml", at: "/rss.xml")
        launch(reset: true)
        openFeeds()
        XCTAssertTrue(app.staticTexts["No feeds yet"].waitForExistence(timeout: 5), "empty feed list")

        let started = Date()
        subscribe(server.url("/rss.xml"))
        XCTAssertTrue(waitForStatus("Subscribed to Fixture RSS: 20 new items"), "subscribed status")
        let seconds = Date().timeIntervalSince(started)
        print("[SC-001] subscribe to a fixture feed took \(String(format: "%.1f", seconds)) s")
        XCTAssertLessThan(seconds, 10, "SC-001")
        let feed = element(labelBeginningWith: "Fixture RSS")
        XCTAssertTrue(feed.waitForExistence(timeout: 5), "feed in the list")
        keepScreenshot("feed list after subscribe")

        // PD-1: tapping a feed shows its items.
        feed.tap()
        XCTAssertTrue(app.navigationBars["Fixture RSS"].waitForExistence(timeout: 5), "the feed's items")
        XCTAssertTrue(inboxRows(containing: "Post 30").firstMatch.waitForExistence(timeout: 5))
        app.navigationBars["Fixture RSS"].buttons["Feeds"].tap()

        backToInbox()
        let newest = inboxRows(containing: "Post 30")
        XCTAssertTrue(newest.firstMatch.waitForExistence(timeout: 10), "newest item in the inbox")
        XCTAssertTrue(
            newest.firstMatch.staticTexts["Fixture RSS"].exists,
            "labelled with the feed's title"
        )
        keepScreenshot("inbox with feed items")
        openSettings()
        XCTAssertEqual(documentCount(), 20, "the newest 20 entries only (D1)")
        closeSettings()

        // The items stay with no server to fetch from.
        server.stop()
        relaunch()
        XCTAssertTrue(inboxRows(containing: "Post 30").firstMatch.waitForExistence(timeout: 10), "kept after relaunch")
    }

    /// FR-002, story 3: a page with several feeds offers them; one already
    /// followed is marked and can't be chosen; choosing one subscribes.
    func testChooseAmongSeveralFeeds() throws {
        try server.serveFixture("site-several.html", at: "/site")
        try server.serveFixture("rss-30.xml", at: "/rss.xml")
        try server.serveFixture("atom.xml", at: "/atom.xml")
        try server.serveFixture("feed.json", at: "/feed.json")
        launch(reset: true)
        openFeeds()
        subscribe(server.url("/atom.xml"))
        XCTAssertTrue(waitForStatus("Subscribed to Fixture Atom: 3 new items"), "first feed")

        subscribe(server.url("/site"))
        XCTAssertTrue(app.navigationBars["Choose a Feed"].waitForExistence(timeout: 15), "candidate picker")
        let followed = app.buttons["Notes, Subscribed"]
        XCTAssertTrue(followed.exists, "the followed feed is marked")
        XCTAssertFalse(followed.isEnabled, "and can't be chosen")
        XCTAssertTrue(app.buttons["Links"].exists)
        keepScreenshot("choose a feed")

        app.buttons["Posts"].tap()
        XCTAssertTrue(waitForStatus("Subscribed to Fixture RSS: 20 new items"), "chosen feed subscribed")
        XCTAssertTrue(element(labelBeginningWith: "Fixture RSS").exists)
        XCTAssertTrue(element(labelBeginningWith: "Fixture Atom").exists)
    }

    /// FR-005: an address that can't be reached says so inline, with no alert,
    /// and the address stays editable.
    func testOfflineSubscribeMessage() {
        launch(reset: true)
        openFeeds()
        subscribe("http://localhost:9/feed.xml")
        let problem = app.descendants(matching: .any).matching(identifier: "subscribe-problem").firstMatch
        XCTAssertTrue(problem.waitForExistence(timeout: 15), "inline message")
        XCTAssertTrue(problem.label.hasSuffix("kento needs a connection to subscribe."), problem.label)
        XCTAssertFalse(app.alerts.firstMatch.exists, "no alert")
        XCTAssertTrue(addressField.isEnabled, "the address stays editable")
        keepScreenshot("offline subscribe")
    }

    /// FR-014, SC-005: a refresh in which no feed can connect shows the
    /// offline line, changes no feed's health, and opens no dialog, on pull to
    /// refresh, relaunch, and return to the foreground.
    func testOfflineRefreshShowsNoDialog() throws {
        try server.serveFixture("atom.xml", at: "/atom.xml")
        launch(reset: true)
        openFeeds()
        subscribe(server.url("/atom.xml"))
        XCTAssertTrue(waitForStatus("Subscribed to Fixture Atom: 3 new items"))

        server.stop()
        pullToRefresh(app.collectionViews.firstMatch)
        XCTAssertTrue(waitForStatus("Offline: showing what's already here"), "offline line")
        XCTAssertFalse(app.alerts.firstMatch.exists, "no alert after pull to refresh")
        XCTAssertFalse(element(labelContaining: "Failing").exists, "health unchanged")
        keepScreenshot("offline refresh")

        relaunch()
        XCTAssertTrue(app.navigationBars["Inbox"].waitForExistence(timeout: 10))
        sleep(2)
        XCTAssertFalse(app.alerts.firstMatch.exists, "no alert after launch")
        XCUIDevice.shared.press(.home)
        sleep(1)
        app.activate()
        XCTAssertTrue(app.navigationBars["Inbox"].waitForExistence(timeout: 10))
        sleep(2)
        XCTAssertFalse(app.alerts.firstMatch.exists, "no alert after returning to the foreground")
        XCTAssertTrue(inboxRows(containing: "Atom three").firstMatch.exists, "items still there")
    }

    /// FR-015, SC-006: a failing feed shows the word "Failing" and the reason,
    /// and the Inbox says a feed couldn't update.
    func testFailingFeedShowsReason() throws {
        try server.serveFixture("atom.xml", at: "/atom.xml")
        launch(reset: true)
        openFeeds()
        subscribe(server.url("/atom.xml"))
        XCTAssertTrue(waitForStatus("Subscribed to Fixture Atom: 3 new items"))

        server.fail("/atom.xml", status: 404)
        let row = element(labelBeginningWith: "Fixture Atom")
        row.press(forDuration: 1.2)
        app.buttons["Refresh"].tap()

        let failing = app.descendants(matching: .any).matching(NSPredicate(
            format: "label BEGINSWITH %@ AND label CONTAINS %@ AND label CONTAINS %@",
            "Fixture Atom", "Failing", "localhost says this feed no longer exists (404)."
        )).firstMatch
        XCTAssertTrue(failing.waitForExistence(timeout: 15), "Failing and the reason, in words")
        XCTAssertFalse(app.alerts.firstMatch.exists, "no alert")
        keepScreenshot("failing feed")

        backToInbox()
        let line = app.buttons["1 feed couldn't update"]
        XCTAssertTrue(line.waitForExistence(timeout: 5), "the Inbox line")
        line.tap()
        XCTAssertTrue(app.buttons["Show All Feeds"].waitForExistence(timeout: 5), "failing feeds only")
        XCTAssertTrue(failing.exists)
    }

    /// FR-006, D2: unsubscribing keeps a tagged item, with its source label,
    /// and removes the untouched ones.
    func testUnsubscribeKeepsTaggedItem() throws {
        try server.serveFixture("rss-30.xml", at: "/rss.xml")
        launch(reset: true)
        openFeeds()
        subscribe(server.url("/rss.xml"))
        XCTAssertTrue(waitForStatus("Subscribed to Fixture RSS: 20 new items"))
        backToInbox()

        let kept = inboxRows(containing: "Post 30").firstMatch
        XCTAssertTrue(kept.waitForExistence(timeout: 10))
        kept.tap()
        app.buttons["Organize"].tap()
        let tagField = app.textFields["Add a tag"]
        XCTAssertTrue(tagField.waitForExistence(timeout: 5), "Organize sheet")
        tagField.tap()
        tagField.typeText("keep")
        app.buttons["Add"].tap()
        app.navigationBars["Organize"].buttons["Done"].tap()
        app.navigationBars.buttons["Inbox"].tap()

        openFeeds()
        element(labelBeginningWith: "Fixture RSS").press(forDuration: 1.2)
        app.buttons["Unsubscribe…"].tap()
        let confirm = app.alerts["Unsubscribe from Fixture RSS?"]
        XCTAssertTrue(confirm.waitForExistence(timeout: 5), "confirmation")
        XCTAssertTrue(confirm.staticTexts.matching(NSPredicate(
            format: "label BEGINSWITH %@", "Items you've read, saved, highlighted, tagged, or filed stay"
        )).firstMatch.exists, "says what stays")
        keepScreenshot("unsubscribe confirmation")
        confirm.buttons["Unsubscribe"].tap()
        XCTAssertTrue(app.staticTexts["No feeds yet"].waitForExistence(timeout: 10), "feed gone")

        backToInbox()
        let kept30 = inboxRows(containing: "Post 30").firstMatch
        XCTAssertTrue(kept30.waitForExistence(timeout: 10), "the tagged item stays")
        XCTAssertTrue(kept30.staticTexts["Fixture RSS"].exists, "with its source label")
        XCTAssertEqual(inboxRows(containing: "Fixture RSS").count, 1, "only the tagged item")
        openSettings()
        XCTAssertEqual(documentCount(), 1, "untouched items removed")
    }

    // MARK: - Steps

    private var addressField: XCUIElement { app.textFields["subscribe-address"] }

    private func openFeeds() {
        let feeds = app.navigationBars["Inbox"].buttons["Feeds"]
        XCTAssertTrue(feeds.waitForExistence(timeout: 10), "Feeds button")
        feeds.tap()
        XCTAssertTrue(app.navigationBars["Feeds"].waitForExistence(timeout: 5), "feed list")
    }

    private func backToInbox() {
        app.navigationBars["Feeds"].buttons["Inbox"].tap()
        XCTAssertTrue(app.navigationBars["Inbox"].waitForExistence(timeout: 5))
    }

    /// Opens the subscribe form from the feed list, types `address`, and
    /// subscribes.
    private func subscribe(_ address: String) {
        app.navigationBars["Feeds"].buttons["Subscribe"].tap()
        XCTAssertTrue(addressField.waitForExistence(timeout: 5), "subscribe form")
        addressField.tap()
        addressField.typeText(address)
        app.navigationBars["Subscribe to a feed"].buttons["Subscribe"].tap()
    }

    private func waitForStatus(_ text: String, timeout: TimeInterval = 15) -> Bool {
        let status = app.staticTexts["feed-status"]
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            if status.exists, status.label == text { return true }
            _ = status.waitForExistence(timeout: 0.5)
        }
        return false
    }

    private func element(labelContaining text: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", text)).firstMatch
    }

    /// Drags the list's first row well down, as a person pulls to refresh.
    private func pullToRefresh(_ list: XCUIElement) {
        let row = list.cells.firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 5), "a row to pull")
        let start = row.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        let end = start.withOffset(CGVector(dx: 0, dy: 400))
        start.press(forDuration: 0.05, thenDragTo: end, withVelocity: .slow, thenHoldForDuration: 0.5)
    }

    private func element(labelBeginningWith text: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH %@", text)).firstMatch
    }
}
