// saya's example as an iOS app (graphics library plan, checkpoint 3): a SwiftUI shell round the
// example's C interface (include/saya_example.h). Everything drawn, and what a touch does, is the
// example's Rust, the same the desktop window and the page run (saya-example/src/app.rs);
// the shell only hands it a Metal layer, the display's frames, touches, the device's heat and the
// app's comings and goings. The template a project's own iOS app starts from.

import SwiftUI

@main
struct SayaExampleApp: App {
    /// In front or not: away, no frames are asked for and the example steps back.
    @Environment(\.scenePhase) private var phase

    var body: some Scene {
        WindowGroup {
            ExampleView(active: phase == .active)
                .ignoresSafeArea()
                .statusBarHidden()
        }
    }
}
