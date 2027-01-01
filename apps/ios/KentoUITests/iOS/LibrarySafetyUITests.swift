import XCTest

/// R-01 and R-02 (#247, ADR-034 D-12): a real library starts empty, a failed
/// open is shown with recovery steps, and share captures wait until the
/// library opens, then land exactly once.
final class LibrarySafetyUITests: KentoUITestCase {
    func testFreshInstallOpensAnEmptyLibrary() {
        launch(reset: true)
        XCTAssertTrue(app.staticTexts["Inbox zero"].waitForExistence(timeout: 10), "empty inbox")
        openSettings()
        XCTAssertEqual(documentCount(), 0, "no demo content in a real library")
        keepScreenshot("R-01 fresh install")
    }

    func testOpenFailureKeepsCapturesUntilTheLibraryOpens() {
        let shared = "https://example.com/ui-test/kept-while-unavailable"

        // The library can't open, and a page shared meanwhile is waiting.
        launch(reset: true, arguments: ["-KentoForceOpenFailure", "YES", "-KentoStageCapture", shared])
        XCTAssertTrue(app.navigationBars["Library Unavailable"].waitForExistence(timeout: 10), "failure screen")
        XCTAssertTrue(app.staticTexts["kento can't open your library"].exists)
        XCTAssertTrue(app.buttons["library-unavailable-retry"].exists, "Try Again")
        let waiting = app.staticTexts["library-unavailable-waiting"]
        XCTAssertTrue(waiting.exists, "waiting captures")
        XCTAssertTrue(waiting.label.hasPrefix("1 item you shared is waiting"), waiting.label)
        XCTAssertFalse(app.tabBars.firstMatch.exists, "no library screens without a library")
        keepScreenshot("R-02 library unavailable")

        // Trying again while it still fails keeps the capture waiting.
        app.buttons["library-unavailable-retry"].tap()
        XCTAssertTrue(app.staticTexts["library-unavailable-waiting"].waitForExistence(timeout: 5))

        // Next launch, the library opens and the capture lands once.
        relaunch()
        let rows = inboxRows(containing: "kept-while-unavailable")
        XCTAssertTrue(rows.firstMatch.waitForExistence(timeout: 15), "capture ingested after relaunch")
        XCTAssertEqual(rows.count, 1, "ingested once")
        keepScreenshot("capture ingested once")

        // And it isn't ingested again on the launch after.
        relaunch()
        XCTAssertTrue(rows.firstMatch.waitForExistence(timeout: 15))
        sleep(2)
        XCTAssertEqual(rows.count, 1, "still once after another launch")
        openSettings()
        XCTAssertEqual(documentCount(), 1)
    }
}
