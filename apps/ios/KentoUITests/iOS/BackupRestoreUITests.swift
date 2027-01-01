import XCTest

/// Spec 001 quickstart §4 on the iPhone Simulator (#276): back up, restore with
/// a preview, refusals, undo, an interrupted restore, captures during a restore,
/// and a clean-install restore. Each test starts from an empty library.
final class BackupRestoreUITests: KentoUITestCase {
    // MARK: - T025 step 3: refusals leave the library unchanged (FR-005)

    func testRefusedBackupsLeaveTheLibraryUnchanged() {
        launch(reset: true, arguments: ["-KentoStageCapture", "https://example.com/ui-test/before-refusals"])
        XCTAssertTrue(inboxRows(containing: "before-refusals").firstMatch.waitForExistence(timeout: 15))
        openSettings()
        XCTAssertEqual(documentCount(), 1)

        let refusals: [(file: String, message: String)] = [
            ("refused-not-a-backup.zip", "This file isn't a kento backup."),
            ("refused-foreign.zip", "This file isn't a kento backup."),
            ("refused-truncated.zip", "This backup is damaged and can't be restored."),
            ("refused-missing-entry.zip", "This backup is damaged and can't be restored."),
            ("refused-newer-version.zip", "This backup was made by a newer version of kento. Update kento to restore it."),
        ]
        for refusal in refusals {
            pickBackup(refusal.file)
            let alert = app.alerts["Restore Failed"]
            XCTAssertTrue(alert.waitForExistence(timeout: 20), "refusal for \(refusal.file)")
            XCTAssertTrue(alert.staticTexts[refusal.message].exists, "\(refusal.file): \(alert.debugDescription)")
            keepScreenshot("refused \(refusal.file)")
            alert.buttons["OK"].tap()
            XCTAssertEqual(documentCount(), 1, "library unchanged after \(refusal.file)")
        }
    }

    // MARK: - T025 step 4 and T044: restore with preview, then undo (FR-004, FR-016–018)

    func testRestoreShowsAPreviewAndCanBeUndone() {
        launch(reset: true, arguments: ["-KentoStageCapture", "https://example.com/ui-test/added-before-restore"])
        XCTAssertTrue(inboxRows(containing: "added-before-restore").firstMatch.waitForExistence(timeout: 15))
        openSettings()

        pickBackup("kento-owner.zip")
        XCTAssertTrue(restorePreview.waitForExistence(timeout: 20), "preview")
        XCTAssertEqual(labeledValue("Items", in: restorePreviewCounts), "2")
        XCTAssertEqual(labeledValue("Highlights", in: restorePreviewCounts), "1")
        XCTAssertEqual(labeledValue("Notes", in: restorePreviewCounts), "1")
        XCTAssertEqual(labeledValue("Feeds", in: restorePreviewCounts), "1")
        XCTAssertEqual(labeledValue("Review cards", in: restorePreviewCounts), "1")
        XCTAssertTrue(app.staticTexts["Restoring replaces your whole library. You can undo this once."].exists)
        keepScreenshot("restore preview")
        app.buttons["Replace Library"].tap()
        dismissAlert(titled: "Restore Complete")

        XCTAssertEqual(documentCount(), 2, "the backup's two items replaced the library")
        let undo = app.buttons["Undo Last Restore…"]
        XCTAssertTrue(undo.waitForExistence(timeout: 5))
        XCTAssertNotNil(labeledValue("Previous library"))
        keepScreenshot("after restore, undo offered")
        closeSettings()
        XCTAssertTrue(inboxRows(containing: "Owner post").firstMatch.waitForExistence(timeout: 10))
        XCTAssertFalse(inboxRows(containing: "added-before-restore").firstMatch.exists, "added item gone")

        openSettings()
        undo.tap()
        let confirm = app.buttons["Undo Restore"]
        XCTAssertTrue(confirm.waitForExistence(timeout: 5), "undo confirmation")
        XCTAssertTrue(app.staticTexts.matching(NSPredicate(
            format: "label BEGINSWITH 'Put back the library replaced on' AND label ENDSWITH 'Changes made since then will be lost.'"
        )).firstMatch.exists, "undo warning")
        keepScreenshot("undo confirmation")
        confirm.tap()
        dismissAlert(titled: "Restore Undone")
        XCTAssertEqual(documentCount(), 1)
        XCTAssertFalse(app.buttons["Undo Last Restore…"].exists, "undo is gone")
        closeSettings()
        XCTAssertTrue(inboxRows(containing: "added-before-restore").firstMatch.waitForExistence(timeout: 10), "added item back")
    }

    // MARK: - T044: low space restores without undo (FR-019)

    func testLowSpaceRestoresWithoutUndo() {
        launch(reset: true, arguments: ["-KentoForceNoRoomForUndo", "YES"])
        openSettings()
        pickBackup("kento-owner.zip")
        XCTAssertTrue(restorePreview.waitForExistence(timeout: 20))
        XCTAssertTrue(app.staticTexts["There isn't enough space to keep your current library, so this restore can't be undone."].exists)
        XCTAssertFalse(app.buttons["Replace Library"].exists)
        keepScreenshot("low space confirmation")
        app.buttons["Restore Without Undo"].tap()
        dismissAlert(titled: "Restore Complete")
        XCTAssertEqual(documentCount(), 2)
        XCTAssertFalse(app.buttons["Undo Last Restore…"].exists, "no undo without the previous library")
    }

    // MARK: - T034 step 2: a protected backup needs its passphrase (FR-010)

    func testProtectedBackupAsksForThePassphraseAndRefusesAWrongOne() {
        launch(reset: true)
        openSettings()
        pickBackup("kento-owner-protected.kentobackup")
        XCTAssertTrue(app.alerts["Enter Passphrase"].waitForExistence(timeout: 20), "passphrase prompt")
        keepScreenshot("passphrase prompt")
        enterPassphrase("not the passphrase")
        let wrong = app.alerts["Wrong Passphrase"]
        XCTAssertTrue(wrong.waitForExistence(timeout: 20), "wrong passphrase refused")
        XCTAssertTrue(wrong.staticTexts["That passphrase didn't open this backup, or the file is damaged."].exists)
        keepScreenshot("wrong passphrase")
        wrong.buttons["Cancel"].tap()
        XCTAssertEqual(documentCount(), 0, "library unchanged")

        restore("kento-owner-protected.kentobackup", passphrase: Self.fixturePassphrase)
        XCTAssertEqual(documentCount(), 2)
    }

    // MARK: - T034 steps 1 and 2: back up, plain and protected (FR-009, FR-010)

    func testBackUpPlainAndProtectedThenRestoreEach() {
        launch(reset: true)
        openSettings()
        restore("kento-owner.zip")

        // Plain: no passphrase, saved to Files.
        app.buttons["Back Up Library…"].tap()
        XCTAssertTrue(app.navigationBars["Back Up Library"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.staticTexts["Without a passphrase, anyone who has the file can read your whole library."].exists)
        keepScreenshot("back up options, plain")
        app.navigationBars["Back Up Library"].buttons["Back Up"].tap()
        saveToFixtureFolder()

        // Protected: the passphrase twice; a mismatch is flagged.
        app.buttons["Back Up Library…"].tap()
        XCTAssertTrue(app.navigationBars["Back Up Library"].waitForExistence(timeout: 5))
        app.switches["Protect with a passphrase"].firstMatch.switches.firstMatch.tap()
        let fields = app.secureTextFields
        XCTAssertTrue(fields.element(boundBy: 1).waitForExistence(timeout: 5))
        fields.element(boundBy: 0).tap()
        fields.element(boundBy: 0).typeText("ui test passphrase")
        fields.element(boundBy: 1).tap()
        fields.element(boundBy: 1).typeText("ui test passphrase?")
        XCTAssertTrue(app.staticTexts["The passphrases don't match."].waitForExistence(timeout: 5))
        XCTAssertFalse(app.navigationBars["Back Up Library"].buttons["Back Up"].isEnabled)
        keepScreenshot("back up options, passphrases differ")
        fields.element(boundBy: 1).typeText(XCUIKeyboardKey.delete.rawValue)
        XCTAssertTrue(app.navigationBars["Back Up Library"].buttons["Back Up"].isEnabled)
        app.navigationBars["Back Up Library"].buttons["Back Up"].tap()
        saveToFixtureFolder()

        // Start from an empty library, then restore each saved backup.
        relaunch(arguments: ["-KentoUITestReset", "YES"])
        openSettings()
        XCTAssertEqual(documentCount(), 0)

        pickBackup("kento-backup-", prefix: true, fileExtension: "kentobackup")
        enterPassphrase("wrong")
        XCTAssertTrue(app.alerts["Wrong Passphrase"].waitForExistence(timeout: 20), "wrong passphrase refused")
        app.alerts["Wrong Passphrase"].buttons["Cancel"].tap()
        XCTAssertEqual(documentCount(), 0)
        pickBackup("kento-backup-", prefix: true, fileExtension: "kentobackup")
        enterPassphrase("ui test passphrase")
        XCTAssertTrue(restorePreview.waitForExistence(timeout: 20))
        XCTAssertTrue(app.staticTexts["Protected with a passphrase"].exists)
        keepScreenshot("saved protected backup preview")
        app.buttons["Replace Library"].tap()
        dismissAlert(titled: "Restore Complete")
        XCTAssertEqual(documentCount(), 2, "the saved protected backup restores the library")

        relaunch(arguments: ["-KentoUITestReset", "YES"])
        openSettings()
        pickBackup("kento-backup-", prefix: true, fileExtension: "zip")
        XCTAssertTrue(restorePreview.waitForExistence(timeout: 20))
        XCTAssertFalse(app.staticTexts["Protected with a passphrase"].exists)
        app.buttons["Replace Library"].tap()
        dismissAlert(titled: "Restore Complete")
        XCTAssertEqual(documentCount(), 2, "the saved plain backup restores the library")
    }

    /// Saves the document the app offers (`fileExporter`) in the fixture
    /// folder, which `scripts/ui-checks.sh` recreates on every run.
    private func saveToFixtureFolder() {
        openFilesFolder(Self.fixtureFolder)
        let save = app.buttons.matching(NSPredicate(format: "label IN {'Save', 'Move'}")).firstMatch
        XCTAssertTrue(save.waitForExistence(timeout: 10), "Save in the export sheet")
        keepScreenshot("save backup to Files")
        save.tap()
        XCTAssertFalse(app.alerts["Backup Not Saved"].waitForExistence(timeout: 3))
        XCTAssertTrue(app.navigationBars["Settings"].waitForExistence(timeout: 10))
    }

    // MARK: - T025 step 5: an interrupted restore never leaves the library empty (FR-003)

    func testKilledDuringRestoreRelaunchesWithALibrary() {
        launch(reset: true, arguments: ["-KentoStageCapture", "https://example.com/ui-test/old-library"])
        XCTAssertTrue(inboxRows(containing: "old-library").firstMatch.waitForExistence(timeout: 15))
        openSettings()
        pickBackup("kento-owner.zip")
        XCTAssertTrue(restorePreview.waitForExistence(timeout: 20))
        app.buttons["Replace Library"].tap()
        app.terminate()

        launch()
        openSettings()
        let count = documentCount()
        // The old library (1 item) or the restored one (2), never empty.
        XCTAssertTrue(count == 1 || count == 2, "documents after relaunch: \(count)")
        keepScreenshot("relaunch after killed restore (\(count) documents)")
    }

    // MARK: - T028 step 8: a clean install restores every record kind (FR-006, SC-002)

    func testCleanInstallRestoresEveryRecordKind() {
        launch(reset: true)
        XCTAssertTrue(app.staticTexts["Inbox zero"].waitForExistence(timeout: 10))
        openSettings()
        restore("kento-owner.zip")
        XCTAssertEqual(documentCount(), 2)
        XCTAssertEqual(labeledValue("Highlights"), "1")
        closeSettings()

        XCTAssertTrue(inboxRows(containing: "Owner post").firstMatch.waitForExistence(timeout: 10), "inbox item")
        app.tabBars.buttons["Saved"].tap()
        XCTAssertTrue(app.cells.containing(NSPredicate(format: "label CONTAINS 'Owner bookmark'")).firstMatch
            .waitForExistence(timeout: 10), "saved bookmark")
        keepScreenshot("clean install: saved")
        app.tabBars.buttons["Review"].tap()
        keepScreenshot("clean install: review")
        app.tabBars.buttons["Search"].tap()
        keepScreenshot("clean install: search")
    }

    // MARK: - Empty backup: relaunch stays empty (R-01 with spec 001)

    func testRestoringAnEmptyBackupStaysEmptyAfterRelaunch() {
        launch(reset: true, arguments: ["-KentoStageCapture", "https://example.com/ui-test/replaced-by-empty"])
        XCTAssertTrue(inboxRows(containing: "replaced-by-empty").firstMatch.waitForExistence(timeout: 15))
        openSettings()
        restore("kento-empty.zip")
        XCTAssertEqual(documentCount(), 0)

        relaunch()
        XCTAssertTrue(app.staticTexts["Inbox zero"].waitForExistence(timeout: 10), "still empty")
        openSettings()
        XCTAssertEqual(documentCount(), 0, "nothing seeded on relaunch")
    }

    // MARK: - T025 step 6: a page shared during a restore lands once, after it (FR-013)

    func testPageSharedDuringARestoreLandsOnceInTheRestoredLibrary() {
        launch(reset: true)
        openSettings()
        pickBackup("kento-owner.zip")
        XCTAssertTrue(restorePreview.waitForExistence(timeout: 20), "preview")

        // While the preview is open, share a page from Safari to kento.
        let safari = XCUIApplication(bundleIdentifier: "com.apple.mobilesafari")
        XCUIDevice.shared.system.open(URL(string: "https://example.com/")!)
        XCTAssertTrue(safari.wait(for: .runningForeground, timeout: 15), "Safari")
        let more = safari.buttons["MoreMenuButton"]
        XCTAssertTrue(more.waitForExistence(timeout: 15))
        XCTAssertTrue(safari.textFields["TabBarItemTitle"].waitForExistence(timeout: 15))
        sleep(2)
        more.tap()
        let share = safari.buttons["ShareButton"]
        XCTAssertTrue(share.waitForExistence(timeout: 5))
        share.tap()
        let kento = safari.cells.matching(identifier: "shareCell").matching(NSPredicate(format: "label == 'kento'")).firstMatch
        XCTAssertTrue(kento.waitForExistence(timeout: 10), "kento in the share sheet")
        kento.tap()
        // The extension shows "Saved to kento" for a moment, then closes the
        // share sheet; the check that counts is that the page lands once below.
        if safari.staticTexts["Saved to kento"].waitForExistence(timeout: 3) {
            keepScreenshot("shared from Safari during restore")
        }
        let closed = NSPredicate(format: "exists == false")
        XCTAssertEqual(XCTWaiter.wait(for: [expectation(for: closed, evaluatedWith: kento)], timeout: 15), .completed,
                       "share sheet closed")

        // Back in kento the preview is still open; the capture waits for it.
        app.activate()
        XCTAssertTrue(restorePreview.waitForExistence(timeout: 10), "preview still open")
        app.buttons["Replace Library"].tap()
        dismissAlert(titled: "Restore Complete")

        // The backup's two items plus the shared page, once.
        let deadline = Date().addingTimeInterval(15)
        while documentCount() != 3, Date() < deadline { sleep(1) }
        XCTAssertEqual(documentCount(), 3, "the shared page landed in the restored library")
        closeSettings()
        let rows = inboxRows(containing: "Example Domain")
        XCTAssertTrue(rows.firstMatch.waitForExistence(timeout: 10))
        XCTAssertEqual(rows.count, 1, "once")
        keepScreenshot("shared page after restore")
    }
}
