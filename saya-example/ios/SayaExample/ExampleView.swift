// The view the example draws into (graphics library plan, checkpoint 3): a UIView whose layer is
// a CAMetalLayer, handed to the library; a display link asking for each frame; UIKit's touches
// passed on as numbers; and iOS's word on the device's heat. The library does everything else:
// the drawing's size for the view, the camera, a lost GPU device met by starting again
// (saya-run's C runner).

import SayaExampleC
import SwiftUI
import UIKit

/// The example's view, in SwiftUI.
struct ExampleView: UIViewRepresentable {
    /// Whether the app is in front.
    let active: Bool

    func makeUIView(context: Context) -> MetalView { MetalView() }

    func updateUIView(_ view: MetalView, context: Context) { view.setActive(active) }
}

/// Why the example couldn't start or draw: the library's words.
struct ExampleError: Error {
    let message: String

    /// The library's reason for the call that just failed, or `fallback` if it gave none.
    static func last(or fallback: String) -> ExampleError {
        guard let text = saya_example_last_error() else { return ExampleError(message: fallback) }
        return ExampleError(message: String(cString: text))
    }
}

/// The device's heat as the library numbers it: ProcessInfo's own order.
func heatCode(_ state: ProcessInfo.ThermalState) -> Int32 {
    switch state {
    case .nominal: Int32(SAYA_HEAT_NOMINAL)
    case .fair: Int32(SAYA_HEAT_FAIR)
    case .serious: Int32(SAYA_HEAT_SERIOUS)
    case .critical: Int32(SAYA_HEAT_CRITICAL)
    @unknown default: Int32(SAYA_HEAT_NOMINAL)
    }
}

final class MetalView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }

    /// The example behind the C interface. `nonisolated(unsafe)` only so `deinit` can stop it:
    /// every other use is on the main actor, as the interface asks.
    nonisolated(unsafe) private var app: OpaquePointer?
    private var link: CADisplayLink?
    /// Small, stable numbers for UIKit's touches, from a touch's start to its end or cancel.
    private var touchIDs: [ObjectIdentifier: Int32] = [:]
    private var nextTouchID: Int32 = 1
    /// The start is on its way: it waits for the first layout with a size.
    private var starting = false
    private var active = true
    private var heatObserver: NSObjectProtocol?
    /// Why the example stopped, shown in its place. Made only then: XCUITest finds a hidden label
    /// all the same, so one kept hidden from the start would read as a failure shown.
    private var failure: UILabel?

    init() {
        super.init(frame: .zero)
        isMultipleTouchEnabled = true
        backgroundColor = .black
        // What the UI tests read: "starting", then "drawing" and where the camera looks from.
        isAccessibilityElement = true
        accessibilityIdentifier = "example"
        accessibilityLabel = "saya's example"
        accessibilityValue = "starting"
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("made in code") }

    deinit {
        if let app { saya_example_stop(app) }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        failure?.frame = bounds.insetBy(dx: 24, dy: 24)
        let scale = window?.screen.scale ?? traitCollection.displayScale
        contentScaleFactor = scale
        if let app {
            saya_example_resize(app, Float(bounds.width), Float(bounds.height), Float(scale))
        } else if !starting, bounds.width > 0, bounds.height > 0 {
            // The first layout with a size. The start blocks the main thread while the pipelines
            // build, so it waits a turn of the run loop.
            starting = true
            DispatchQueue.main.async { [weak self] in self?.start() }
        }
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window == nil {
            link?.invalidate()
            link = nil
            if let heatObserver { NotificationCenter.default.removeObserver(heatObserver) }
            heatObserver = nil
        }
    }

    private func start() {
        let layer = Unmanaged.passUnretained(self.layer).toOpaque()
        guard
            let app = saya_example_start(
                layer, Float(bounds.width), Float(bounds.height), Float(contentScaleFactor), true)
        else {
            fail(ExampleError.last(or: "The example didn't start."))
            return
        }
        self.app = app
        // The device's heat now, and whenever iOS says it changed (on a thread of its own, so
        // the word is taken on the main queue).
        _ = saya_example_heat(app, heatCode(ProcessInfo.processInfo.thermalState))
        heatObserver = NotificationCenter.default.addObserver(
            forName: ProcessInfo.thermalStateDidChangeNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let app = self?.app else { return }
                _ = saya_example_heat(app, heatCode(ProcessInfo.processInfo.thermalState))
            }
        }
        let link = CADisplayLink(target: self, selector: #selector(step(_:)))
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 30, maximum: 60, preferred: 60)
        link.isPaused = !active
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    @objc private func step(_ link: CADisplayLink) {
        guard let app else { return }
        switch saya_example_frame(app, link.timestamp) {
        case 1: describe()
        case -1:
            link.invalidate()
            self.link = nil
            fail(ExampleError.last(or: "The example stopped drawing."))
        default: break
        }
    }

    /// The app came to the front (true) or stepped back.
    func setActive(_ active: Bool) {
        guard active != self.active else { return }
        self.active = active
        link?.isPaused = !active
        if let app { saya_example_active(app, active) }
    }

    /// What the UI tests read: that it draws, and where the camera looks from.
    private func describe() {
        guard let app else { return }
        var eye = [Float](repeating: 0, count: 3)
        guard saya_example_eye(app, &eye) else { return }
        accessibilityValue = String(format: "drawing from %.3f, %.3f, %.3f", eye[0], eye[1], eye[2])
    }

    private func fail(_ error: ExampleError) {
        accessibilityValue = "failed"
        let label = failure ?? UILabel()
        label.textColor = .white
        label.numberOfLines = 0
        label.textAlignment = .center
        label.accessibilityIdentifier = "failure"
        label.text = "The example can't run here: \(error.message)"
        label.frame = bounds.insetBy(dx: 24, dy: 24)
        if failure == nil { addSubview(label) }
        failure = label
    }

    // MARK: touches, passed on as numbers

    private func send(_ phase: Int32, _ touch: UITouch, id: Int32) {
        guard let app else { return }
        let at = touch.location(in: self)
        saya_example_touch(app, phase, id, Float(at.x), Float(at.y), touch.timestamp)
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches {
            let id = nextTouchID
            // Wrapping is fine: ids only need to differ among the few touches down at once.
            nextTouchID = nextTouchID == Int32.max ? 1 : nextTouchID + 1
            touchIDs[ObjectIdentifier(touch)] = id
            send(Int32(SAYA_TOUCH_BEGAN), touch, id: id)
        }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches {
            guard let id = touchIDs[ObjectIdentifier(touch)] else { continue }
            send(Int32(SAYA_TOUCH_MOVED), touch, id: id)
        }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches {
            guard let id = touchIDs.removeValue(forKey: ObjectIdentifier(touch)) else { continue }
            send(Int32(SAYA_TOUCH_ENDED), touch, id: id)
        }
        describe()
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches {
            guard let id = touchIDs.removeValue(forKey: ObjectIdentifier(touch)) else { continue }
            send(Int32(SAYA_TOUCH_CANCELLED), touch, id: id)
        }
    }
}
