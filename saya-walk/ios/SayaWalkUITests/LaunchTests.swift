// The walk's app in the simulator (the additions plan, checkpoint 3): it starts and draws a first
// frame; a finger held on the left half and pushed up walks the walker; one dragged across the
// right half turns them. The view says each in its accessibility value ("drawing at x, z facing
// yaw"), which WalkView.swift sets from the library after each touch.

import XCTest

final class LaunchTests: XCTestCase {
    override func setUp() {
        continueAfterFailure = false
    }

    /// The walk's view, once it draws.
    @MainActor
    private func drawingView(_ app: XCUIApplication) -> XCUIElement {
        app.launch()
        let view = app.otherElements["walk"]
        XCTAssertTrue(view.waitForExistence(timeout: 30), "the walk's view is there")
        // The first frame: building the pipelines takes seconds in the simulator.
        let drawing = NSPredicate(format: "value BEGINSWITH 'drawing'")
        wait(for: [expectation(for: drawing, evaluatedWith: view)], timeout: 120)
        XCTAssertFalse(app.staticTexts["failure"].exists, "no failure shown")
        return view
    }

    /// Waits for the view to say something other than `before`.
    @MainActor
    private func waitForChange(_ view: XCUIElement, from before: String) {
        let moved = NSPredicate(format: "value BEGINSWITH 'drawing' AND value != %@", before)
        wait(for: [expectation(for: moved, evaluatedWith: view)], timeout: 30)
    }

    @MainActor
    func testAFingerOnTheLeftHalfWalks() throws {
        let view = drawingView(XCUIApplication())
        let before = view.value as? String ?? ""
        // Held and pushed up the view: the walker walks while it's held.
        let from = view.coordinate(withNormalizedOffset: CGVector(dx: 0.25, dy: 0.75))
        let to = view.coordinate(withNormalizedOffset: CGVector(dx: 0.25, dy: 0.6))
        from.press(forDuration: 0.1, thenDragTo: to, withVelocity: .slow, thenHoldForDuration: 1.5)
        waitForChange(view, from: before)
    }

    @MainActor
    func testAFingerOnTheRightHalfLooksRound() throws {
        let view = drawingView(XCUIApplication())
        let before = view.value as? String ?? ""
        let from = view.coordinate(withNormalizedOffset: CGVector(dx: 0.6, dy: 0.5))
        let to = view.coordinate(withNormalizedOffset: CGVector(dx: 0.9, dy: 0.5))
        from.press(forDuration: 0.1, thenDragTo: to)
        waitForChange(view, from: before)
    }
}
