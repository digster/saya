import { existsSync, readFileSync, statSync } from "node:fs";
import { dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { appTestCommand } from "@saya/tools/ios";
import { describe, expect, it } from "vitest";
import {
  EXAMPLE_PROJECT,
  EXAMPLE_SCHEME,
  SIMULATOR_TARGET,
  SIMULATOR_TESTS,
  WALK_PROJECT,
  WALK_SCHEME,
  testExecutables,
} from "./ios.ts";

// `pnpm check:ios`'s plain parts: which test binaries it finds, and that what it names exists
// (which simulator it picks is `@saya/tools/ios`'s, tested there). Running it needs a Mac with
// Xcode.

const repo = (path: string) => fileURLToPath(new URL(`../${path}`, import.meta.url));

describe("check:ios", () => {
  it("finds the test binaries in cargo's messages, and nothing else", () => {
    const messages = [
      JSON.stringify({
        reason: "compiler-artifact",
        target: { kind: ["test"] },
        executable: "/t/interface-1",
      }),
      JSON.stringify({ reason: "compiler-artifact", target: { kind: ["lib"] }, executable: null }),
      JSON.stringify({
        reason: "compiler-artifact",
        target: { kind: ["bin"] },
        executable: "/t/saya-example",
      }),
      JSON.stringify({ reason: "build-finished", success: true }),
      "   Compiling saya-example v0.1.0",
    ].join("\n");
    expect(testExecutables(messages)).toEqual(["/t/interface-1"]);
  });

  it("runs the example's and the walk's C interfaces' tests, which exist", () => {
    for (const { crate, test } of SIMULATOR_TESTS) {
      expect(existsSync(repo(`${crate}/tests/${test}.rs`)), `${crate}/tests/${test}.rs`).toBe(true);
    }
  });

  it("builds for a target the toolchain file fetches", () => {
    expect(readFileSync(repo("rust-toolchain.toml"), "utf8")).toContain(`"${SIMULATOR_TARGET}"`);
  });

  it.each([
    ["example", EXAMPLE_PROJECT, EXAMPLE_SCHEME],
    ["walk", WALK_PROJECT, WALK_SCHEME],
  ])("runs the %s's app through its own project and scheme", (_, project, scheme) => {
    const command = appTestCommand("pro", "/tmp/e.xcresult", { project, scheme });
    expect(command.args.slice(0, 5)).toEqual(["test", "-project", project, "-scheme", scheme]);
    for (const file of ["project.pbxproj", `xcshareddata/xcschemes/${scheme}.xcscheme`]) {
      expect({ file, exists: existsSync(repo(`${project}/${file}`)) }).toEqual({
        file,
        exists: true,
      });
    }
  });

  it.each([
    ["example", EXAMPLE_PROJECT],
    ["walk", WALK_PROJECT],
  ])(
    "the %s's app copies the project's assets/ into its bundle, by a script it runs",
    (_, project) => {
      const pbxproj = readFileSync(repo(`${project}/project.pbxproj`), "utf8");
      expect(pbxproj).toContain('shellScript = "\\"$SRCROOT/Config/copy-assets.sh\\"\\n";');
      expect(pbxproj).toContain("/* Copy the assets */,");
      const script = repo(`${dirname(project)}/Config/copy-assets.sh`);
      expect(statSync(script).mode & 0o111, "executable").not.toBe(0);
    },
  );
});
