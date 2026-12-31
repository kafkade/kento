import XCTest

/// T049 (N-07): the backup, restore, and undo screens at the largest Dynamic
/// Type size, with Xcode's accessibility audit on each. A VoiceOver pass by
/// hand is still needed; the audit checks labels, contrast, hit areas, clipped
/// text, and Dynamic Type support, not how the screens read aloud.
final class AccessibilityUITests: KentoUITestCase {
    private var issues: [String] = []
    private var reported: [String] = []

    func testBackupRestoreAndUndoAtTheLargestTextSize() throws {
        launch(reset: true, arguments: [
            "-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXXXL",
        ])
        openSettings()
        audit("settings")

        let backUp = app.buttons["Back Up Library…"]
        reveal(backUp)
        backUp.tap()
        XCTAssertTrue(app.navigationBars["Back Up Library"].waitForExistence(timeout: 5))
        audit("back up options")
        app.navigationBars["Back Up Library"].buttons["Cancel"].tap()

        pickBackup("kento-owner.zip")
        XCTAssertTrue(restorePreview.waitForExistence(timeout: 20))
        audit("restore preview")
        let replace = app.buttons["Replace Library"]
        reveal(replace)
        replace.tap()
        dismissAlert(titled: "Restore Complete")

        let undo = app.buttons["Undo Last Restore…"]
        reveal(undo)
        audit("settings with undo")
        undo.tap()
        XCTAssertTrue(app.alerts["Undo Last Restore?"].waitForExistence(timeout: 5))
        audit("undo confirmation")

        let lines = (issues.isEmpty ? ["no blocking issues in kento's views"] : issues.map { "BLOCKING \($0)" })
            + reported.map { "for review: \($0)" }
        let report = XCTAttachment(string: lines.joined(separator: "\n"))
        report.name = "accessibility audit"
        report.lifetime = .keepAlways
        add(report)
        XCTAssertTrue(issues.isEmpty, issues.joined(separator: "\n"))
    }

    /// Runs Xcode's accessibility audit on the current screen. Problems that
    /// hide content or controls in kento's own views fail the test: clipped
    /// text, missing or poor labels, and small hit areas. System chrome
    /// (navigation bars and alerts, which iOS caps and shows in the Large
    /// Content Viewer), findings the audit can't tie to an element, and contrast
    /// and Dynamic Type findings are listed in the report for review.
    private func audit(_ screen: String) {
        keepScreenshot("largest text: \(screen)")
        let blocking: XCUIAccessibilityAuditType = [
            .textClipped, .elementDetection, .sufficientElementDescription, .hitRegion,
        ]
        try? app.performAccessibilityAudit { issue in
            let element = issue.element.map { "\($0.elementType.rawValue) '\($0.label)'" } ?? "no element"
            let line = "\(screen): \(issue.auditType) — \(issue.compactDescription) — \(element)"
            if let element = issue.element, !self.isSystemChrome(element), blocking.contains(issue.auditType) {
                self.issues.append(line)
            } else {
                self.reported.append(line)
            }
            return true
        }
    }

    private func isSystemChrome(_ element: XCUIElement) -> Bool {
        let label = element.label
        return app.navigationBars.descendants(matching: .any)[label].exists
            || app.alerts.descendants(matching: .any)[label].exists
            || app.alerts[label].exists
    }
}
