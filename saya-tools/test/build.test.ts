// @saya/tools/build: the commands a page's module is built with, and the versions the wasm-bindgen
// CLI is held to.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import {
  bindgenArgs,
  cargoArgs,
  installHint,
  lockedVersion,
  parseCliVersion,
  parsePinnedVersion,
  TARGET,
  WasmBuildError,
  wasmFile,
} from "../build.js";

/** Rubirium's workspace, two folders up: its manifest and lockfile are real ones to read. */
const SAYA = join(import.meta.dirname, "..", "..");

describe("the build's commands", () => {
  it("builds every crate asked for in one cargo run, their libraries alone if asked", () => {
    expect(cargoArgs({ manifest: "core/Cargo.toml", crates: ["a", "b"], profile: "dev" })).toEqual([
      "build",
      "--manifest-path",
      "core/Cargo.toml",
      "-p",
      "a",
      "-p",
      "b",
      "--target",
      TARGET,
    ]);
    const release = cargoArgs({
      manifest: "Cargo.toml",
      crates: ["orbit"],
      profile: "release",
      lib: true,
    });
    expect(release).toEqual([
      "build",
      "--manifest-path",
      "Cargo.toml",
      "-p",
      "orbit",
      "--lib",
      "--target",
      TARGET,
      "--release",
    ]);
  });

  it("finds the module where cargo writes it for each profile", () => {
    expect(wasmFile("/w/target", "dev", "orbit")).toBe(
      join("/w/target", TARGET, "debug", "orbit.wasm"),
    );
    expect(wasmFile("/w/target", "release", "orbit")).toBe(
      join("/w/target", TARGET, "release", "orbit.wasm"),
    );
  });

  it("writes a web module, with the glue's checks in dev and names dropped only when asked", () => {
    const base = { outDir: "web/pkg", outName: "orbit", wasm: "orbit.wasm" };
    const dev = bindgenArgs({ ...base, profile: "dev", removeNames: true });
    expect(dev).toEqual([
      "--target",
      "web",
      "--out-dir",
      "web/pkg",
      "--out-name",
      "orbit",
      "--debug",
      "orbit.wasm",
    ]);
    expect(bindgenArgs({ ...base, profile: "release" })).not.toContain("--remove-name-section");
    expect(bindgenArgs({ ...base, profile: "release", removeNames: true })).toContain(
      "--remove-name-section",
    );
    expect(bindgenArgs({ ...base, profile: "release" })).not.toContain("--debug");
  });
});

describe("the wasm-bindgen version", () => {
  it("reads the CLI's", () => {
    expect(parseCliVersion("wasm-bindgen 0.2.129\n")).toBe("0.2.129");
    expect(parseCliVersion("command not found")).toBeUndefined();
  });

  it("reads a manifest's pin", () => {
    const toml = 'libm = "0.2.16"\nwasm-bindgen = "=0.2.129"  # pinned\njs-sys = "0.3.106"\n';
    expect(parsePinnedVersion(toml)).toBe("0.2.129");
    expect(parsePinnedVersion('wasm-bindgen-test = "0.3.79"')).toBeUndefined();
  });

  it("reads a lockfile's, which is what the module is built with", () => {
    const lock =
      '[[package]]\nname = "wasm-bindgen-macro"\nversion = "9.9.9"\n\n[[package]]\nname = "wasm-bindgen"\nversion = "0.2.129"\nsource = "registry+…"\n';
    expect(lockedVersion(lock, "wasm-bindgen")).toBe("0.2.129");
    expect(lockedVersion(lock, "js-sys")).toBeUndefined();
    // Rubirium's own: its lock agrees with its pin.
    const pinned = parsePinnedVersion(readFileSync(join(SAYA, "Cargo.toml"), "utf8"));
    expect(pinned).toBeDefined();
    expect(lockedVersion(readFileSync(join(SAYA, "Cargo.lock"), "utf8"), "wasm-bindgen")).toBe(
      pinned,
    );
  });

  it("names the command that installs the right CLI", () => {
    expect(installHint("0.2.129")).toBe(
      "cargo install wasm-bindgen-cli --version 0.2.129 --locked",
    );
    expect(new WasmBuildError("failed", "cargo's output").output).toBe("cargo's output");
    expect(new WasmBuildError("failed").name).toBe("WasmBuildError");
  });
});
