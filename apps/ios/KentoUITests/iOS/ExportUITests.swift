import XCTest

/// T047 (FR-015): OPML and JSON export through the share sheet.
final class ExportUITests: KentoUITestCase {
    func testExportSubscriptionsAndLibraryThroughTheShareSheet() {
        launch(reset: true)
        openSettings()
        restore("kento-owner.zip")

        for (button, file) in [
            ("Export Subscriptions (OPML)", "kento-subscriptions.opml"),
            ("Export Library (JSON)", "kento-library.json"),
        ] {
            app.buttons[button].tap()
            let share = app.buttons["Share \(file)"]
            XCTAssertTrue(share.waitForExistence(timeout: 20), "\(file) is ready")
            keepScreenshot("\(file) ready")
            share.tap()

            let saveToFiles = app.cells["Save to Files"].firstMatch
            let saveButton = app.buttons["Save to Files"].firstMatch
            XCTAssertTrue(saveToFiles.waitForExistence(timeout: 10) || saveButton.exists, "share sheet for \(file)")
            keepScreenshot("\(file) share sheet")
            (saveToFiles.exists ? saveToFiles : saveButton).tap()
            openFilesFolder(nil)
            let save = app.buttons.matching(NSPredicate(format: "label IN {'Save', 'Move'}")).firstMatch
            XCTAssertTrue(save.waitForExistence(timeout: 10))
            save.tap()
            let replace = app.buttons["Replace"]
            if replace.waitForExistence(timeout: 3) { replace.tap() }

            let done = app.navigationBars["Export"].buttons["Done"]
            XCTAssertTrue(done.waitForExistence(timeout: 10))
            done.tap()
        }
    }
}
