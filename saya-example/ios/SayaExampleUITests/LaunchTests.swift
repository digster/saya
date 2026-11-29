// The example's app in the simulator (graphics library plan, checkpoint 3): it starts, draws a
// first frame, and a drag across it orbits the camera. The view says both in its accessibility
// value ("drawing from x, y, z"), which ExampleView.swift sets from the library.

import XCTest

final class LaunchTests: XCTestCase {
    override func setUp() {
        continueAfterFailure = false
    }

    @MainActor
    func testItDrawsAndADragOrbitsTheCamera() throws {
        let app = XCUIApplication()
        app.launch()
        let view = app.otherElements["example"]
        XCTAssertTrue(view.waitForExistence(timeout: 30), "the example's view is there")
        // The first frame: building the pipelines takes seconds in the simulator.
        let drawing = NSPredicate(format: "value BEGINSWITH 'drawing'")
        wait(for: [expectation(for: drawing, evaluatedWith: view)], timeout: 120)
        XCTAssertFalse(app.staticTexts["failure"].exists, "no failure shown")
        let before = view.value as? String ?? ""

        view.swipeLeft()
        let moved = NSPredicate(format: "value BEGINSWITH 'drawing' AND value != %@", before)
        wait(for: [expectation(for: moved, evaluatedWith: view)], timeout: 30)
    }
}
