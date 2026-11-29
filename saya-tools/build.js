// @saya/tools/build: a crate built for the page (graphics library plan, checkpoint 6; it was the
// lab's `lab/dev-server/src/wasm-build.ts` and the example's `tests/example.ts`).
//
//   cargo build --target wasm32-unknown-unknown   → <target>/wasm32-unknown-unknown/<profile>/<artifact>.wasm
//   wasm-bindgen --target web                      → <outDir>/<artifact>.js, _bg.wasm, .d.ts
//
// One cargo run builds every crate asked for, so they share their compiled dependencies. The
// wasm-bindgen CLI must be exactly the version of the `wasm-bindgen` crate the module was built
// with: the generated glue and the module are a matched pair, and a mismatch fails at load time
// with an obscure error. So the CLI is checked first, once a process, and a mismatch names the
// command that installs the right one.
//
// `--target web` writes a plain ES module whose `init()` fetches the .wasm through
// `new URL(…, import.meta.url)`, which a page without a build step and Vite both load as it is.

import { spawn } from "node:child_process";
import { join } from "node:path";

/** The WebAssembly target every page's module is built for. */
export const TARGET = "wasm32-unknown-unknown";

/** A failed build, carrying the tools' output so a caller can show it (a terminal, an overlay). */
export class WasmBuildError extends Error {
  /** @param {string} message @param {string} [output] */
  constructor(message, output = "") {
    super(message);
    this.name = "WasmBuildError";
    this.output = output;
  }
}

/** The version in `wasm-bindgen --version`'s output ("wasm-bindgen 0.2.129"). */
export function parseCliVersion(output) {
  return /wasm-bindgen\s+(\d+\.\d+\.\d+)/.exec(output)?.[1];
}

/** The version a manifest pins the crate to (`wasm-bindgen = "=0.2.129"`). */
export function parsePinnedVersion(cargoToml) {
  return /^wasm-bindgen\s*=\s*"=?(\d+\.\d+\.\d+)"/m.exec(cargoToml)?.[1];
}

/** The version of package `name` in a Cargo.lock's text: what the module is really built with. */
export function lockedVersion(cargoLock, name) {
  const escaped = name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const entry = new RegExp(
    `\\[\\[package\\]\\]\\s*\\nname = "${escaped}"\\s*\\nversion = "([^"]+)"`,
  );
  return entry.exec(cargoLock)?.[1];
}

/** The command that installs the wasm-bindgen CLI at `version`. */
export function installHint(version) {
  return `cargo install wasm-bindgen-cli --version ${version ?? "<the crate's version>"} --locked`;
}

/** cargo's arguments: `crates` from `manifest` for wasm32, their libraries alone with `lib`. */
export function cargoArgs({ manifest, crates, profile, lib = false }) {
  return [
    "build",
    "--manifest-path",
    manifest,
    ...crates.flatMap((crate) => ["-p", crate]),
    ...(lib ? ["--lib"] : []),
    "--target",
    TARGET,
    ...(profile === "release" ? ["--release"] : []),
  ];
}

/** Where cargo writes `artifact`'s module under `targetDir` for `profile`. */
export function wasmFile(targetDir, profile, artifact) {
  return join(targetDir, TARGET, profile === "release" ? "release" : "debug", `${artifact}.wasm`);
}

/**
 * wasm-bindgen's arguments: the module at `wasm` and its glue, as an ES module named `outName`
 * in `outDir`. A dev build keeps the glue's extra checks; `removeNames` drops a release module's
 * function names (an eighth of a large module, but a profiler's names with them).
 */
export function bindgenArgs({ profile, outDir, outName, wasm, removeNames = false }) {
  return [
    "--target",
    "web",
    "--out-dir",
    outDir,
    "--out-name",
    outName,
    ...(profile === "dev" ? ["--debug"] : []),
    ...(profile === "release" && removeNames ? ["--remove-name-section"] : []),
    wasm,
  ];
}

/**
 * Runs `command` in `cwd`: "inherit" streams its output to the terminal, "pipe" collects it.
 * Resolves with its exit code and what it printed; rejects only if it couldn't start.
 */
export function run(command, args, cwd, stdio = "pipe") {
  return new Promise((resolvePromise, reject) => {
    const child = spawn(command, args, {
      cwd,
      stdio: stdio === "inherit" ? "inherit" : ["ignore", "pipe", "pipe"],
    });
    let output = "";
    child.stdout?.on("data", (chunk) => (output += chunk.toString()));
    child.stderr?.on("data", (chunk) => (output += chunk.toString()));
    child.on("error", reject);
    child.on("close", (code) => resolvePromise({ code, output }));
  });
}

/** Each version's check, so a process asks the CLI once. */
const checks = new Map();

/**
 * Checks that the wasm-bindgen CLI is installed and, given a `version`, that it's that one.
 * Once a process for each version; a failed check is forgotten, so the next build tries again
 * after the CLI is installed.
 */
export function checkBindgen(version, cwd = process.cwd()) {
  const key = version ?? "";
  let check = checks.get(key);
  if (!check) {
    check = (async () => {
      let result;
      try {
        result = await run("wasm-bindgen", ["--version"], cwd, "pipe");
      } catch {
        throw new WasmBuildError(
          `wasm-bindgen CLI not found. Install it with:\n  ${installHint(version)}`,
        );
      }
      const installed = parseCliVersion(result.output);
      if (version && installed !== version) {
        throw new WasmBuildError(
          `wasm-bindgen CLI ${installed ?? "(unknown)"} does not match the crate's ${version}.\n` +
            `The two must match exactly. Install the right one with:\n  ${installHint(version)}`,
        );
      }
    })();
    checks.set(key, check);
    check.catch(() => checks.delete(key));
  }
  return check;
}

/**
 * Builds `modules` (each a crate, the artifact cargo names after it, and where its page module
 * goes) in one cargo run from `manifest`, then writes each one's module and glue. `targetDir`
 * is cargo's (a workspace's `target/`); `bindgenVersion` is the crate's, checked against the
 * CLI. Throws {@link WasmBuildError} with the tools' output on a failure.
 */
export async function buildWasm({
  cwd,
  manifest,
  targetDir,
  profile,
  modules,
  stdio = "pipe",
  bindgenVersion,
  lib = false,
}) {
  const started = performance.now();
  await checkBindgen(bindgenVersion, cwd);
  const crates = modules.map((module) => module.crate);
  const cargo = await run("cargo", cargoArgs({ manifest, crates, profile, lib }), cwd, stdio);
  if (cargo.code !== 0) {
    throw new WasmBuildError(`cargo build of ${crates.join(", ")} failed`, cargo.output);
  }
  for (const module of modules) {
    const args = bindgenArgs({
      profile,
      outDir: module.outDir,
      outName: module.artifact,
      wasm: wasmFile(targetDir, profile, module.artifact),
      removeNames: module.removeNames ?? false,
    });
    const bindgen = await run("wasm-bindgen", args, cwd, stdio);
    if (bindgen.code !== 0) {
      throw new WasmBuildError(
        `wasm-bindgen failed to write the module for ${module.crate}`,
        bindgen.output,
      );
    }
  }
  return { profile, durationMs: Math.round(performance.now() - started) };
}
