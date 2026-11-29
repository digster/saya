// @saya/tools/ios: which simulator a project's app runs in (moved with it from Rubirium's
// tests/ios.ts), and the commands that build, find and test the app. Running them needs a Mac.

import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import {
  appBuildCommand,
  appTestCommand,
  builtApp,
  iosApp,
  openSimulatorCommands,
  pickSimulator,
  simulatorApps,
  xcodeBundleOf,
} from "../ios.js";

const SAYA = join(import.meta.dirname, "..", "..");

const list = (devices: Record<string, { udid: string; name: string; state: string }[]>) =>
  JSON.stringify({ devices });

const runtime = (major: number, minor: number) =>
  `com.apple.CoreSimulator.SimRuntime.iOS-${major}-${minor}`;

describe("the simulator", () => {
  it("prefers a booted iPhone, then an iPhone 17 Pro on the newest iOS", () => {
    const devices = {
      [runtime(26, 0)]: [{ udid: "old-pro", name: "iPhone 17 Pro", state: "Shutdown" }],
      [runtime(26, 2)]: [
        { udid: "air", name: "iPhone Air", state: "Shutdown" },
        { udid: "pro", name: "iPhone 17 Pro", state: "Shutdown" },
        { udid: "ipad", name: "iPad Pro 13-inch (M5)", state: "Booted" },
      ],
    };
    expect(pickSimulator(list(devices))).toEqual({
      udid: "pro",
      name: "iPhone 17 Pro",
      runtime: "iOS 26.2",
      booted: false,
    });
    devices[runtime(26, 0)]![0]!.state = "Booted";
    expect(pickSimulator(list(devices))?.udid).toBe("old-pro");
  });

  it("takes the newest iOS's first iPhone when there's no 17 Pro, and none without iPhones", () => {
    const devices = {
      [runtime(26, 1)]: [{ udid: "air", name: "iPhone Air", state: "Shutdown" }],
      [runtime(25, 4)]: [{ udid: "16e", name: "iPhone 16e", state: "Shutdown" }],
      "com.apple.CoreSimulator.SimRuntime.watchOS-12-0": [
        { udid: "watch", name: "Apple Watch", state: "Booted" },
      ],
    };
    expect(pickSimulator(list(devices))?.udid).toBe("air");
    expect(pickSimulator(list({ [runtime(26, 2)]: [] }))).toBeUndefined();
  });
});

describe("the app", () => {
  it("is the project's one Xcode project, its scheme named as it", () => {
    const app = iosApp(join(SAYA, "saya-example"));
    expect(app).toEqual({
      project: join(SAYA, "saya-example", "ios", "SayaExample.xcodeproj"),
      scheme: "SayaExample",
      derivedData: join(SAYA, "saya-example", "ios", "build"),
    });
    expect(() => iosApp(join(SAYA, "saya-tools"))).toThrow(/expected one Xcode project/);
  });

  it("is built for the simulator into the project's own folder, and tested there", () => {
    const app = { project: "/p/ios/Orbit.xcodeproj", scheme: "Orbit", derivedData: "/p/ios/build" };
    const build = appBuildCommand("pro", app);
    expect(build.command).toBe("xcodebuild");
    expect(build.args).toEqual([
      "build",
      "-project",
      "/p/ios/Orbit.xcodeproj",
      "-scheme",
      "Orbit",
      "-configuration",
      "Debug",
      "-destination",
      "platform=iOS Simulator,id=pro",
      "-derivedDataPath",
      "/p/ios/build",
      "-quiet",
    ]);
    expect(builtApp(app)).toBe("/p/ios/build/Build/Products/Debug-iphonesimulator/Orbit.app");
    const test = appTestCommand("pro", "/tmp/r.xcresult", app);
    expect(test.args.slice(0, 5)).toEqual([
      "test",
      "-project",
      "/p/ios/Orbit.xcodeproj",
      "-scheme",
      "Orbit",
    ]);
    expect(test.args).toContain("/tmp/r.xcresult");
  });
});

describe("the Simulator app", () => {
  // `open -a Simulator` failed on a Mac ("Unable to find application named 'Simulator'"), and so
  // did its usual path in Xcode's developer folder ("no such file") and its bundle identifier: the
  // app booted and ran in a simulator nobody could see. So it's looked for: the usual path where it
  // exists, else Spotlight, else inside the Xcode bundle xcode-select names.
  const made: string[] = [];
  afterEach(() => {
    for (const dir of made.splice(0)) rmSync(dir, { recursive: true, force: true });
  });

  /** A fake Xcode bundle with Simulator.app at `place` (under Xcode.app), its developer folder. */
  function xcodeWith(place: string): { developer: string; app: string } {
    const root = mkdtempSync(join(tmpdir(), "saya-xcode-"));
    made.push(root);
    const xcode = join(root, "Xcode.app");
    const developer = join(xcode, "Contents", "Developer");
    mkdirSync(join(developer, "Applications"), { recursive: true });
    const app = join(xcode, place);
    mkdirSync(join(app, "Contents", "MacOS"), { recursive: true });
    return { developer, app };
  }

  it("is found at its usual path in the developer folder", () => {
    const { developer, app } = xcodeWith(
      join("Contents", "Developer", "Applications", "Simulator.app"),
    );
    expect(xcodeBundleOf(`${developer}\n`)).toBe(join(developer, "..", ".."));
    expect(simulatorApps(`${developer}\n`)).toEqual([app]);
  });

  it("is found wherever this Xcode keeps it, when not at its usual path", () => {
    const place = join(
      "Contents",
      "Developer",
      "Platforms",
      "iPhoneSimulator.platform",
      "Developer",
      "Applications",
      "Simulator.app",
    );
    const { developer, app } = xcodeWith(place);
    expect(simulatorApps(developer)).toEqual([app]);
  });

  // Xcode 27 has no Simulator app: Device Hub shows a simulator's screen (the user's Xcode 27.2
  // showed Orbit running there, opened from Xcode › Open Developer Tool › Device Hub).
  it("is Xcode 27's Device Hub, where Xcode has no Simulator app", () => {
    const { developer, app } = xcodeWith(join("Contents", "Applications", "Device Hub.app"));
    expect(simulatorApps(developer)).toEqual([app]);
  });

  it("is the Simulator app over Device Hub, where an Xcode has both", () => {
    const { developer, app } = xcodeWith(join("Contents", "Applications", "Device Hub.app"));
    const simulator = join(developer, "Applications", "Simulator.app");
    mkdirSync(simulator, { recursive: true });
    expect(simulatorApps(developer)).toEqual([simulator]);
    expect(app).toMatch(/Device Hub\.app$/);
  });

  it("is opened from each place found, then by its identifier, then by Device Hub's name", () => {
    const fallbacks = [
      { command: "open", args: ["-b", "com.apple.iphonesimulator"] },
      { command: "open", args: ["-a", "Device Hub"] },
    ];
    expect(openSimulatorCommands(["/X/Simulator.app"])).toEqual([
      { command: "open", args: ["-a", "/X/Simulator.app"] },
      ...fallbacks,
    ]);
    expect(openSimulatorCommands([])).toEqual(fallbacks);
    expect(xcodeBundleOf("")).toBeUndefined();
    expect(simulatorApps("")).toEqual([]);
  });
});
