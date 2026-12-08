// saya's walk as an iOS app (the additions plan, checkpoint 3): a SwiftUI shell round the walk's
// C interface (include/saya_walk.h), made from the example's as `saya new` makes a project's.
// Everything drawn, and what a finger, a key or a pad does, is the walk's Rust, the same the
// desktop window and the page run (saya-walk/src/app.rs); the shell only hands it a Metal layer,
// the display's frames, touches, keys, pads, the safe area, the device's heat and the app's
// comings and goings.

import SwiftUI

@main
struct SayaWalkApp: App {
    /// In front or not: away, no frames are asked for and the walk steps back.
    @Environment(\.scenePhase) private var phase

    var body: some Scene {
        WindowGroup {
            WalkView(active: phase == .active)
                .ignoresSafeArea()
                .statusBarHidden()
        }
    }
}
