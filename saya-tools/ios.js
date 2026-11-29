// @saya/tools/ios: a saya project's iOS app in the simulator, on a Mac with Xcode (graphics
// library plan, checkpoint 6; picking a simulator and running an app's tests were Rubirium's
// `tests/ios.ts`, which takes them from here now).
//
//   saya ios [dir]            builds the project's app, installs it in a simulator and opens it
//   saya ios [dir] --test     runs its unit and UI tests there instead
//
// The app is the project's `ios/<Name>.xcodeproj`, its scheme named as the project. Its first
// build step compiles the project's Rust for the simulator (`ios/Config/build-rust.sh`), so the
// first build takes minutes. The simulator is an iPhone already booted, or else an iPhone 17 Pro
// on the newest iOS, or else the newest iOS's first iPhone; one this booted is left running, as
// the app is in it.

import { spawnSync } from "node:child_process";
import { existsSync, readdirSync } from "node:fs";
import { platform } from "node:os";
import { join, resolve } from "node:path";

/** A simulator runtime's iOS version: "com.apple.CoreSimulator.SimRuntime.iOS-26-2" → [26, 2];
 * empty for another platform's (watchOS, tvOS). */
function version(runtime) {
  return (/iOS-(\d+)-(\d+)/.exec(runtime) ?? []).slice(1).map(Number);
}

/** The simulator to use, from `xcrun simctl list devices available -j`'s answer: an iPhone
 * already booted, or else an iPhone 17 Pro on the newest iOS, or else the newest iOS's first
 * iPhone. `undefined` if there's none. */
export function pickSimulator(listJson) {
  const devices = JSON.parse(listJson).devices;
  // Newest first.
  const runtimes = Object.keys(devices)
    .filter((runtime) => version(runtime).length === 2)
    .toSorted((a, b) => {
      const [a1 = 0, a2 = 0] = version(a);
      const [b1 = 0, b2 = 0] = version(b);
      return b1 - a1 || b2 - a2;
    });
  const iphones = runtimes.flatMap((runtime) =>
    (devices[runtime] ?? [])
      .filter((device) => device.name.startsWith("iPhone"))
      .map((device) => ({ ...device, runtime })),
  );
  const pick =
    iphones.find((device) => device.state === "Booted") ??
    iphones.find((device) => device.name === "iPhone 17 Pro") ??
    iphones[0];
  if (!pick) return undefined;
  const [major, minor] = version(pick.runtime);
  return {
    udid: pick.udid,
    name: pick.name,
    runtime: `iOS ${major}.${minor}`,
    booted: pick.state === "Booted",
  };
}

/** An app's unit and UI tests (`project`'s `scheme`) on the simulator `udid`, their results (and
 * a UI test's screenshots) in `resultBundle`. Xcode's own DerivedData, so a later run from Xcode
 * builds on it. */
export function appTestCommand(udid, resultBundle, { project, scheme }) {
  return {
    command: "xcodebuild",
    args: [
      "test",
      "-project",
      project,
      "-scheme",
      scheme,
      "-destination",
      `platform=iOS Simulator,id=${udid}`,
      "-resultBundlePath",
      resultBundle,
      "-quiet",
    ],
  };
}

/** The project's iOS app in `dir`: its one `ios/*.xcodeproj`, and the scheme named as it. */
export function iosApp(dir) {
  const ios = join(resolve(dir), "ios");
  const projects = existsSync(ios) ? readdirSync(ios).filter((f) => f.endsWith(".xcodeproj")) : [];
  if (projects.length !== 1) {
    throw new Error(`expected one Xcode project in ${ios}, found ${projects.length}`);
  }
  const scheme = projects[0].slice(0, -".xcodeproj".length);
  return { project: join(ios, projects[0]), scheme, derivedData: join(ios, "build") };
}

/** Building the app for the simulator `udid`, into the project's own `ios/build/`. */
export function appBuildCommand(udid, { project, scheme, derivedData }) {
  return {
    command: "xcodebuild",
    args: [
      "build",
      "-project",
      project,
      "-scheme",
      scheme,
      "-configuration",
      "Debug",
      "-destination",
      `platform=iOS Simulator,id=${udid}`,
      "-derivedDataPath",
      derivedData,
      "-quiet",
    ],
  };
}

/** Where that build leaves the app. */
export function builtApp({ scheme, derivedData }) {
  return join(derivedData, "Build", "Products", "Debug-iphonesimulator", `${scheme}.app`);
}

/** Simulator.app's bundle identifier, which `open -b` finds if Launch Services knows it. */
const SIMULATOR_BUNDLE = "com.apple.iphonesimulator";

/** The `.app` bundle a developer folder is inside (`…/Xcode.app/Contents/Developer`), if any. */
export function xcodeBundleOf(developerDir) {
  const developer = developerDir.trim();
  const at = developer.lastIndexOf(".app/");
  return at < 0 ? undefined : developer.slice(0, at + ".app".length);
}

/** Each line of `command`'s output that names an app, or none if it can't run (not a Mac). */
function appsFrom(command, args) {
  const result = spawnSync(command, args, { encoding: "utf8" });
  if (result.error || result.status !== 0) return [];
  return result.stdout
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line.endsWith(".app"));
}

/** The apps that show a simulator's screen, preferred first: the Simulator app, and Device Hub,
 * which takes its place in Xcode 27 (Xcode › Open Developer Tool › Device Hub). */
const SIMULATOR_VIEWERS = ["Simulator.app", "Device Hub.app"];

/**
 * Where an app that shows the simulator is, given the developer folder `xcode-select -p` names
 * (`developerDir`, its output): the Simulator app at its usual place there if it exists, else
 * what Spotlight finds by its bundle identifier, else a search of that Xcode's bundle for it or
 * for Device Hub, the Simulator app first. On a Mac with Xcode 27.2, `open -a Simulator`, the
 * usual path and the bundle identifier all failed, leaving the app running in a simulator with no
 * window: that Xcode has no Simulator app, and Device Hub shows the simulator's screen instead.
 */
export function simulatorApps(developerDir) {
  const developer = developerDir.trim();
  if (developer) {
    const usual = join(developer, "Applications", "Simulator.app");
    if (existsSync(usual)) return [usual];
  }
  const spotlight = appsFrom("mdfind", [`kMDItemCFBundleIdentifier == '${SIMULATOR_BUNDLE}'`]);
  if (spotlight.length > 0) return [...new Set(spotlight)];
  const xcode = xcodeBundleOf(developer);
  if (!xcode) return [];
  // A few levels down (the Simulator app was once in the simulator platform's own
  // Developer/Applications; Device Hub is in the bundle's Applications, as Instruments is).
  const names = SIMULATOR_VIEWERS.flatMap((name, i) => [...(i ? ["-o"] : []), "-name", name]);
  const args = [xcode, "-maxdepth", "8", "-type", "d", "(", ...names, ")", "-prune", "-print"];
  const rank = (app) => SIMULATOR_VIEWERS.indexOf(app.slice(app.lastIndexOf("/") + 1));
  return [...new Set(appsFrom("find", args))].toSorted((a, b) => rank(a) - rank(b));
}

/** The ways to show the simulator, in order: each app found, then the Simulator app by its
 * identifier, then Device Hub by its name (which Launch Services may know once it has opened). */
export function openSimulatorCommands(apps) {
  return [
    ...apps.map((app) => ({ command: "open", args: ["-a", app] })),
    { command: "open", args: ["-b", SIMULATOR_BUNDLE] },
    { command: "open", args: ["-a", "Device Hub"] },
  ];
}

/** Runs `command` with its output on the terminal; whether it succeeded. */
function run({ command, args }) {
  const result = spawnSync(command, args, { stdio: "inherit" });
  return !result.error && result.status === 0;
}

/** Runs `command` without its output (a try that may fail); whether it succeeded. */
function runQuietly({ command, args }) {
  const result = spawnSync(command, args, { stdio: "ignore" });
  return !result.error && result.status === 0;
}

/** `command`'s output, or throws with what it printed. */
function read(command, args) {
  const result = spawnSync(command, args, { encoding: "utf8" });
  if (result.error) throw result.error;
  if (result.status !== 0)
    throw new Error(`${command} ${args.join(" ")} failed:\n${result.stderr}`);
  return result.stdout;
}

/**
 * Builds the project in `dir`'s app and opens it in a simulator, or with `test` runs its tests
 * there. `log` hears the steps. Resolves with whether it all worked. A Mac's only.
 */
export async function runIos(dir, { test = false, log = () => {} } = {}) {
  if (platform() !== "darwin") throw new Error("saya ios needs a Mac with Xcode");
  const app = iosApp(dir);
  const simulator = pickSimulator(read("xcrun", ["simctl", "list", "devices", "available", "-j"]));
  if (!simulator) {
    throw new Error("no iPhone simulator: add one in Xcode (Settings › Components)");
  }
  log(`${simulator.name}, ${simulator.runtime} (${simulator.udid})`);
  if (!simulator.booted) {
    run({ command: "xcrun", args: ["simctl", "boot", simulator.udid] });
    run({ command: "xcrun", args: ["simctl", "bootstatus", simulator.udid, "-b"] });
  }
  if (test) {
    const results = join(app.derivedData, `tests-${Date.now()}.xcresult`);
    const ok = run(appTestCommand(simulator.udid, results, app));
    log(`${ok ? "passed" : "failed"}; the results are in ${results}`);
    return ok;
  }
  // Show the simulator: booted by simctl, it has no window until the Simulator app (Device Hub
  // from Xcode 27) opens.
  let developer = "";
  try {
    developer = read("xcode-select", ["-p"]);
  } catch {
    // No developer folder named: the bundle identifier may still find it.
  }
  const opened = openSimulatorCommands(simulatorApps(developer)).find(runQuietly);
  if (opened) log(`showing the simulator (${opened.args.at(-1)})`);
  else {
    log(
      "couldn't find the Simulator app or Device Hub: open it from Xcode " +
        "(Xcode › Open Developer Tool › Device Hub, or Simulator before Xcode 27)",
    );
  }
  log(`building ${app.scheme} (its Rust first: minutes the first time)…`);
  if (!run(appBuildCommand(simulator.udid, app))) return false;
  const built = builtApp(app);
  if (!run({ command: "xcrun", args: ["simctl", "install", simulator.udid, built] })) return false;
  const bundle = read("plutil", [
    "-extract",
    "CFBundleIdentifier",
    "raw",
    "-o",
    "-",
    join(built, "Info.plist"),
  ]).trim();
  log(`opening ${bundle}`);
  return run({ command: "xcrun", args: ["simctl", "launch", simulator.udid, bundle] });
}
