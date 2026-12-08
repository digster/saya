/**
 * `pnpm check:ios`: saya on iOS, in the simulator, on a Mac with Xcode. Run it from the
 * repository's root. In order, stopping at nothing:
 *
 * 1. the example's C interface's tests, inside the simulator (saya-run's C runner, drawing to a
 *    real Metal layer as the app's view hands one over);
 * 2. every pipeline the example builds, inside the simulator (`saya-example --check`);
 * 3. a frame at a phone's size, the simulator's against this Mac's (`--capture`, `--compare`);
 * 4. the example's app, its UI test (saya-example/ios/, `xcodebuild test`);
 * 5. a project made from the example by `saya new` on this checkout, its app's UI test: its app
 *    builds its own Rust (ios/Config/build-rust.sh), as any made project's does;
 * 6. the walk (saya's second example, the additions plan): its C interface's tests in step 1,
 *    every pipeline it builds in the simulator (`saya-walk --check`), and its app's UI tests
 *    (saya-walk/ios/), a finger walking and looking round.
 *
 * The simulator runs a Rust binary built for it with `xcrun simctl spawn`, reading the
 * repository's files from the Mac's disk, so the tests and the checks need no app round them. The
 * check boots an iPhone simulator if none is running, and shuts it down again after.
 */
import { spawnSync, type SpawnSyncOptions } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { platform, tmpdir } from "node:os";
import { join } from "node:path";
import { appTestCommand, pickSimulator } from "@saya/tools/ios";
import { makeProject } from "@saya/tools/new";

/** The simulator's Rust target on Apple silicon. */
export const SIMULATOR_TARGET = "aarch64-apple-ios-sim";

/** The tests run inside the simulator: the example's and the walk's C interfaces, on saya-run's C
 * runner. */
export const SIMULATOR_TESTS: readonly { readonly crate: string; readonly test: string }[] = [
  { crate: "saya-example", test: "interface" },
  { crate: "saya-walk", test: "interface" },
];

/** The example's iOS app, and its frame compared with the Mac's: the opening view at a phone's size. */
export const EXAMPLE_PROJECT = "saya-example/ios/SayaExample.xcodeproj";
export const EXAMPLE_SCHEME = "SayaExample";
export const EXAMPLE_CAPTURE = { size: "393x852", tolerance: "1" } as const;

/** The walk's iOS app (the additions plan, checkpoint 3). */
export const WALK_PROJECT = "saya-walk/ios/SayaWalk.xcodeproj";
export const WALK_SCHEME = "SayaWalk";

/** One command: the program, its arguments and anything set in its environment. */
export interface Command {
  readonly command: string;
  readonly args: readonly string[];
  readonly env?: Readonly<Record<string, string>>;
}

/** The test binaries in `cargo test --no-run --message-format=json`'s output. */
export function testExecutables(cargoJson: string): string[] {
  return cargoJson
    .split("\n")
    .filter((line) => line.startsWith("{"))
    .map((line) => JSON.parse(line) as Record<string, unknown>)
    .filter(
      (message) =>
        message["reason"] === "compiler-artifact" &&
        typeof message["executable"] === "string" &&
        (message["target"] as { kind?: string[] } | undefined)?.kind?.includes("test"),
    )
    .map((message) => message["executable"] as string);
}

/** The example's window runner on this Mac, with `args`. */
function cargoExample(...args: string[]): Command {
  return { command: "cargo", args: ["run", "-q", "-p", "saya-example", "--", ...args] };
}

/** Runs `command`, its output shown; whether it succeeded. */
function run({ command, args, env }: Command, options: SpawnSyncOptions = {}): boolean {
  console.log(`$ ${command} ${args.join(" ")}`);
  const result = spawnSync(command, args, {
    stdio: "inherit",
    ...options,
    env: { ...process.env, ...env },
  });
  return result.status === 0;
}

/** Runs `command` and returns its standard output, or throws with its standard error. */
function read({ command, args, env }: Command): string {
  const result = spawnSync(command, args, {
    encoding: "utf8",
    maxBuffer: 256 * 2 ** 20,
    env: { ...process.env, ...env },
  });
  if (result.status !== 0) {
    throw new Error(`${command} ${args.join(" ")} failed:\n${result.stderr}`);
  }
  return result.stdout;
}

function check(): void {
  const simulator = pickSimulator(
    read({ command: "xcrun", args: ["simctl", "list", "devices", "available", "-j"] }),
  );
  if (!simulator) {
    console.error("check:ios: no iPhone simulator. Add one in Xcode (Settings › Components).");
    process.exitCode = 1;
    return;
  }
  console.log(`check:ios: ${simulator.name}, ${simulator.runtime} (${simulator.udid})`);
  if (!simulator.booted) {
    run({ command: "xcrun", args: ["simctl", "boot", simulator.udid] });
    run({ command: "xcrun", args: ["simctl", "bootstatus", simulator.udid, "-b"] });
  }
  // A GPU test that finds no adapter passes elsewhere; in the simulator that would hide a failure.
  // A binary spawned in the simulator has no cargo round it to say where its crate's files are
  // (saya-run's `files::read`), so it's told: the crate's `assets/`, on the Mac's disk.
  const spawn = (crate: string, binary: string, ...args: string[]): Command => ({
    command: "xcrun",
    args: ["simctl", "spawn", simulator.udid, binary, ...args],
    env: {
      SIMCTL_CHILD_SAYA_REQUIRE_GPU: "1",
      SIMCTL_CHILD_SAYA_ASSETS: join(process.cwd(), crate, "assets"),
    },
  });
  const results: { name: string; ok: boolean }[] = [];
  const step = (name: string, body: () => boolean) => {
    console.log(`\n▶ ${name}`);
    let ok = false;
    try {
      ok = body();
    } catch (error) {
      console.error(error instanceof Error ? error.message : error);
    }
    results.push({ name, ok });
  };
  const target = ["--target", SIMULATOR_TARGET];
  const targetDir = process.env["CARGO_TARGET_DIR"] ?? join(process.cwd(), "target");
  const captures = mkdtempSync(join(tmpdir(), "saya-check-ios-"));
  try {
    step("The example's and the walk's C interfaces' tests, in the simulator", () => {
      // One crate at a time, so each binary is run with its own crate's files.
      return SIMULATOR_TESTS.map(({ crate, test }) => {
        const binaries = testExecutables(
          read({
            command: "cargo",
            args: [
              "test",
              "-p",
              crate,
              "--test",
              test,
              ...target,
              "--no-run",
              "--message-format=json",
            ],
          }),
        );
        if (binaries.length !== 1) {
          throw new Error(`built ${binaries.length} test binaries for ${crate}'s ${test}, not 1`);
        }
        return run(spawn(crate, binaries[0]!));
      }).every(Boolean);
    });
    // The example's command line without a window, built for the simulator.
    const example = join(targetDir, SIMULATOR_TARGET, "debug", "saya-example");
    const built = run({
      command: "cargo",
      args: ["build", "-p", "saya-example", "--bin", "saya-example", ...target],
    });
    step("The example, every pipeline in the simulator (saya-example --check)", () =>
      built ? run(spawn("saya-example", example, "--check")) : false,
    );
    step(`The example, a ${EXAMPLE_CAPTURE.size} frame, the simulator's against the Mac's`, () => {
      const sim = join(captures, "example-simulator.png");
      const mac = join(captures, "example-mac.png");
      return (
        built &&
        run(spawn("saya-example", example, "--capture", sim, "--size", EXAMPLE_CAPTURE.size)) &&
        run(cargoExample("--capture", mac, "--size", EXAMPLE_CAPTURE.size)) &&
        run(cargoExample("--compare", sim, mac, "--tolerance", EXAMPLE_CAPTURE.tolerance))
      );
    });
    step("The example's app, its UI test (saya-example/ios/, xcodebuild test)", () =>
      run(
        appTestCommand(simulator.udid, join(captures, "example-tests.xcresult"), {
          project: EXAMPLE_PROJECT,
          scheme: EXAMPLE_SCHEME,
        }),
      ),
    );
    // The walk's command line without a window, built for the simulator.
    const walk = join(targetDir, SIMULATOR_TARGET, "debug", "saya-walk");
    step("The walk, every pipeline in the simulator (saya-walk --check)", () =>
      run({
        command: "cargo",
        args: ["build", "-p", "saya-walk", "--bin", "saya-walk", ...target],
      })
        ? run(spawn("saya-walk", walk, "--check"))
        : false,
    );
    step("The walk's app, its UI tests (saya-walk/ios/, xcodebuild test)", () =>
      run(
        appTestCommand(simulator.udid, join(captures, "walk-tests.xcresult"), {
          project: WALK_PROJECT,
          scheme: WALK_SCHEME,
        }),
      ),
    );
    // A project made from the example on this checkout (by path, so it tests saya as it stands,
    // not its last tag), in a folder of its own.
    step("A project made by saya new, its app's UI test (xcodebuild test)", () => {
      const made = makeProject({ dir: join(captures, "orbit"), local: true });
      return run(
        appTestCommand(simulator.udid, join(captures, "made-tests.xcresult"), {
          project: join(made.dir, "ios", `${made.names.pascal}.xcodeproj`),
          scheme: made.names.pascal,
        }),
      );
    });
  } finally {
    if (!simulator.booted) run({ command: "xcrun", args: ["simctl", "shutdown", simulator.udid] });
  }
  const passed = results.every((result) => result.ok);
  // The frames and the apps' test results are kept only when they're worth looking at.
  if (passed) rmSync(captures, { recursive: true, force: true });
  else console.log(`\nThe frames and the apps' test results are in ${captures}`);
  console.log(`\ncheck:ios (${simulator.name}, ${simulator.runtime})`);
  for (const { name, ok } of results) console.log(`  ${ok ? "✓" : "✗"} ${name}`);
  process.exitCode = passed ? 0 : 1;
}

// Run as a command, not when a test imports the lists.
if (process.argv[1]?.endsWith("ios.ts")) {
  if (platform() !== "darwin") {
    console.error("check:ios needs a Mac with Xcode.");
    process.exitCode = 1;
  } else check();
}
