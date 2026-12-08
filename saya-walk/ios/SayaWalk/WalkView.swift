// The view the walk draws into (the additions plan, checkpoint 3), made from the example's as
// `saya new` makes a project's: a UIView whose layer is a CAMetalLayer, handed to the library; a
// display link asking for each frame; UIKit's touches passed on as numbers; and iOS's word on the
// device's heat. Beside the example's, what the walk is steered by on a phone or a tablet:
//
// - an attached keyboard's keys, by their place (UIKey's USB usage), down and up;
// - the connected game controllers (GameController), each read before a frame in the standard
//   layout saya-run's pads use;
// - the safe area, so the walk knows what the notch and the home indicator cover.
//
// The library does everything else: the drawing's size for the view, what a finger, a key or a
// stick does, a lost GPU device met by starting again (saya-run's C runner).

import GameController
import SayaWalkC
import SwiftUI
import UIKit

/// The walk's view, in SwiftUI.
struct WalkView: UIViewRepresentable {
    /// Whether the app is in front.
    let active: Bool

    func makeUIView(context: Context) -> MetalView { MetalView() }

    func updateUIView(_ view: MetalView, context: Context) { view.setActive(active) }
}

/// Why the walk couldn't start or draw: the library's words.
struct WalkError: Error {
    let message: String

    /// The library's reason for the call that just failed, or `fallback` if it gave none.
    static func last(or fallback: String) -> WalkError {
        guard let text = saya_walk_last_error() else { return WalkError(message: fallback) }
        return WalkError(message: String(cString: text))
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

/// What's held with a key, as the library's SAYA_KEY_ bits.
func modifierBits(_ flags: UIKeyModifierFlags) -> UInt32 {
    var bits: UInt32 = 0
    if flags.contains(.shift) { bits |= UInt32(SAYA_KEY_SHIFT) }
    if flags.contains(.command) || flags.contains(.control) { bits |= UInt32(SAYA_KEY_COMMAND) }
    if flags.contains(.alternate) { bits |= UInt32(SAYA_KEY_ALT) }
    return bits
}

/// A game controller as the library takes it: SAYA_PAD_FLAT numbers, its id, its buttons in the
/// standard layout's order, then its sticks (x right, y down, as a browser's are).
func padValues(_ pad: GCExtendedGamepad, id: Int32) -> [Float] {
    var buttons = [Float](repeating: 0, count: Int(SAYA_PAD_BUTTONS))
    let set = { (index: Int32, button: GCControllerButtonInput?) in
        buttons[Int(index)] = button?.value ?? 0
    }
    set(Int32(SAYA_PAD_SOUTH), pad.buttonA)
    set(Int32(SAYA_PAD_EAST), pad.buttonB)
    set(Int32(SAYA_PAD_WEST), pad.buttonX)
    set(Int32(SAYA_PAD_NORTH), pad.buttonY)
    set(Int32(SAYA_PAD_LEFT_SHOULDER), pad.leftShoulder)
    set(Int32(SAYA_PAD_RIGHT_SHOULDER), pad.rightShoulder)
    set(Int32(SAYA_PAD_LEFT_TRIGGER), pad.leftTrigger)
    set(Int32(SAYA_PAD_RIGHT_TRIGGER), pad.rightTrigger)
    set(Int32(SAYA_PAD_SELECT), pad.buttonOptions)
    set(Int32(SAYA_PAD_START), pad.buttonMenu)
    set(Int32(SAYA_PAD_LEFT_STICK), pad.leftThumbstickButton)
    set(Int32(SAYA_PAD_RIGHT_STICK), pad.rightThumbstickButton)
    set(Int32(SAYA_PAD_UP), pad.dpad.up)
    set(Int32(SAYA_PAD_DOWN), pad.dpad.down)
    set(Int32(SAYA_PAD_LEFT), pad.dpad.left)
    set(Int32(SAYA_PAD_RIGHT), pad.dpad.right)
    set(Int32(SAYA_PAD_HOME), pad.buttonHome)
    // GameController's sticks read y up; the standard layout's read it down.
    let axes: [Float] = [
        pad.leftThumbstick.xAxis.value, -pad.leftThumbstick.yAxis.value,
        pad.rightThumbstick.xAxis.value, -pad.rightThumbstick.yAxis.value,
    ]
    return [Float(id)] + buttons + axes
}

final class MetalView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }

    /// The walk behind the C interface. `nonisolated(unsafe)` only so `deinit` can stop it:
    /// every other use is on the main actor, as the interface asks.
    nonisolated(unsafe) private var app: OpaquePointer?
    private var link: CADisplayLink?
    /// Small, stable numbers for UIKit's touches, from a touch's start to its end or cancel.
    private var touchIDs: [ObjectIdentifier: Int32] = [:]
    private var nextTouchID: Int32 = 1
    /// Small, stable numbers for the game controllers, from connected to pulled out.
    private var padIDs: [ObjectIdentifier: Int32] = [:]
    private var nextPadID: Int32 = 1
    /// The start is on its way: it waits for the first layout with a size.
    private var starting = false
    private var active = true
    private var heatObserver: NSObjectProtocol?
    /// Why the walk stopped, shown in its place. Made only then: XCUITest finds a hidden label
    /// all the same, so one kept hidden from the start would read as a failure shown.
    private var failure: UILabel?

    init() {
        super.init(frame: .zero)
        isMultipleTouchEnabled = true
        backgroundColor = .black
        // What the UI tests read: "starting", then "drawing" and where the walker is.
        isAccessibilityElement = true
        accessibilityIdentifier = "walk"
        accessibilityLabel = "saya's walk"
        accessibilityValue = "starting"
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("made in code") }

    deinit {
        if let app { saya_walk_stop(app) }
    }

    // An attached keyboard's keys come to the first responder: the view, once it's on screen.
    override var canBecomeFirstResponder: Bool { true }

    override func layoutSubviews() {
        super.layoutSubviews()
        failure?.frame = bounds.insetBy(dx: 24, dy: 24)
        let scale = window?.screen.scale ?? traitCollection.displayScale
        contentScaleFactor = scale
        if let app {
            saya_walk_resize(app, Float(bounds.width), Float(bounds.height), Float(scale))
        } else if !starting, bounds.width > 0, bounds.height > 0 {
            // The first layout with a size. The start blocks the main thread while the pipelines
            // build, so it waits a turn of the run loop.
            starting = true
            DispatchQueue.main.async { [weak self] in self?.start() }
        }
    }

    override func safeAreaInsetsDidChange() {
        super.safeAreaInsetsDidChange()
        sendInsets()
    }

    private func sendInsets() {
        guard let app else { return }
        let insets = safeAreaInsets
        saya_walk_insets(
            app, Float(insets.top), Float(insets.right), Float(insets.bottom), Float(insets.left))
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window == nil {
            link?.invalidate()
            link = nil
            if let heatObserver { NotificationCenter.default.removeObserver(heatObserver) }
            heatObserver = nil
        } else {
            becomeFirstResponder()
        }
    }

    /// How many figures walk the loop: one, unless the app is launched with `-figures 100` (a
    /// scheme's arguments in Xcode), to weigh what they cost on a phone.
    private static var figures: UInt32 {
        let asked = UserDefaults.standard.integer(forKey: "figures")
        return UInt32(asked > 0 ? min(asked, 1000) : 1)
    }

    /// How the walk smooths its edges: MSAA, unless the app is launched with `-antialias traa`
    /// or `-antialias off` (a scheme's arguments in Xcode, or after the bundle identifier in
    /// `xcrun simctl launch`), to weigh what each costs on a phone.
    private static var antialias: UInt32 {
        switch UserDefaults.standard.string(forKey: "antialias") {
        case "traa": UInt32(SAYA_WALK_TRAA)
        case "off": UInt32(SAYA_WALK_ANTIALIAS_OFF)
        default: UInt32(SAYA_WALK_MSAA)
        }
    }

    private func start() {
        let layer = Unmanaged.passUnretained(self.layer).toOpaque()
        guard
            let app = saya_walk_start(
                layer, Float(bounds.width), Float(bounds.height), Float(contentScaleFactor), true,
                Self.antialias, Self.figures)
        else {
            fail(WalkError.last(or: "The walk didn't start."))
            return
        }
        self.app = app
        sendInsets()
        // The device's heat now, and whenever iOS says it changed (on a thread of its own, so
        // the word is taken on the main queue).
        _ = saya_walk_heat(app, heatCode(ProcessInfo.processInfo.thermalState))
        heatObserver = NotificationCenter.default.addObserver(
            forName: ProcessInfo.thermalStateDidChangeNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let app = self?.app else { return }
                _ = saya_walk_heat(app, heatCode(ProcessInfo.processInfo.thermalState))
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
        sendPads(app)
        switch saya_walk_frame(app, link.timestamp) {
        case 1: describe()
        case -1:
            link.invalidate()
            self.link = nil
            fail(WalkError.last(or: "The walk stopped drawing."))
        default: break
        }
    }

    /// The connected game controllers, before a frame. The library tells the walk once when the
    /// last is pulled out, so an empty list each frame after costs nothing.
    private func sendPads(_ app: OpaquePointer) {
        let pads = GCController.controllers().compactMap { controller in
            controller.extendedGamepad.map { (ObjectIdentifier(controller), $0) }
        }
        padIDs = padIDs.filter { known in pads.contains { $0.0 == known.key } }
        var values: [Float] = []
        for (key, pad) in pads {
            let id = padIDs[key] ?? nextPadID
            if padIDs[key] == nil {
                padIDs[key] = id
                nextPadID = nextPadID == Int32.max ? 1 : nextPadID + 1
            }
            values += padValues(pad, id: id)
        }
        values.withUnsafeBufferPointer { buffer in
            saya_walk_pads(app, buffer.baseAddress, UInt32(buffer.count))
        }
    }

    /// The app came to the front (true) or stepped back.
    func setActive(_ active: Bool) {
        guard active != self.active else { return }
        self.active = active
        link?.isPaused = !active
        if let app { saya_walk_active(app, active) }
    }

    /// What the UI tests read: that it draws, and where the walker stands and faces.
    private func describe() {
        guard let app else { return }
        var walker = [Float](repeating: 0, count: 5)
        guard saya_walk_walker(app, &walker) else { return }
        accessibilityValue = String(
            format: "drawing at %.3f, %.3f facing %.3f", walker[0], walker[2], walker[3])
    }

    private func fail(_ error: WalkError) {
        accessibilityValue = "failed"
        let label = failure ?? UILabel()
        label.textColor = .white
        label.numberOfLines = 0
        label.textAlignment = .center
        label.accessibilityIdentifier = "failure"
        label.text = "This app can't run here: \(error.message)"
        label.frame = bounds.insetBy(dx: 24, dy: 24)
        if failure == nil { addSubview(label) }
        failure = label
    }

    // MARK: touches, passed on as numbers

    private func send(_ phase: Int32, _ touch: UITouch, id: Int32) {
        guard let app else { return }
        let at = touch.location(in: self)
        saya_walk_touch(app, phase, id, Float(at.x), Float(at.y), touch.timestamp)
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

    // MARK: an attached keyboard's keys, by their place

    /// Passes each press with a key to the walk; the rest, and the keys it doesn't read (Command
    /// with a letter, say), go on to UIKit. Whether any was the walk's.
    private func sendKeys(_ presses: Set<UIPress>, down: Bool) -> Set<UIPress> {
        var unread: Set<UIPress> = []
        for press in presses {
            guard let app, let key = press.key else {
                unread.insert(press)
                continue
            }
            // The character it types: 0 for none (an arrow, Shift).
            let character = key.characters.unicodeScalars.first?.value ?? 0
            let read = saya_walk_key(
                app, UInt32(key.keyCode.rawValue), character, down, modifierBits(key.modifierFlags))
            if !read { unread.insert(press) }
        }
        return unread
    }

    override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        let unread = sendKeys(presses, down: true)
        if !unread.isEmpty { super.pressesBegan(unread, with: event) }
    }

    override func pressesEnded(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        let unread = sendKeys(presses, down: false)
        if !unread.isEmpty { super.pressesEnded(unread, with: event) }
    }

    override func pressesCancelled(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        // A press cancelled (the app stepping back, a system shortcut) is a key let go.
        let unread = sendKeys(presses, down: false)
        if !unread.isEmpty { super.pressesCancelled(unread, with: event) }
    }
}
