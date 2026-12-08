// @saya/tools/project: a saya project as the command finds it (graphics library plan, checkpoint 6).
//
// A project is a folder with a crate (its Cargo.toml, a library cargo can build as a cdylib for
// the page) and its page (`web/`, the module written to `web/pkg/`). The crate may be a member of
// a larger workspace, as saya's example is of Rubirium's, so cargo is asked where the workspace's
// lockfile and target folder are rather than assuming them.

import { spawnSync } from "node:child_process";
import { cpSync, existsSync, readFileSync, rmSync } from "node:fs";
import { basename, join, resolve } from "node:path";
import { buildWasm, lockedVersion } from "./build.js";

/**
 * The project in `dir`, from `cargo metadata`'s answer (`metadata`, its parsed JSON): its crate's
 * name, the library's artifact, the manifest, the workspace's root, lockfile and target folder,
 * and the page's folders. Throws if no package's manifest is `dir`'s or it has no library.
 */
export function projectFrom(metadata, dir) {
  const root = resolve(dir);
  const manifest = join(root, "Cargo.toml");
  const found = metadata.packages.find((p) => resolve(p.manifest_path) === manifest);
  if (!found) throw new Error(`${manifest} isn't a package cargo knows in this workspace`);
  const library = found.targets.find(
    (t) => t.kind.includes("cdylib") || t.kind.includes("lib") || t.kind.includes("rlib"),
  );
  if (!library) throw new Error(`${found.name} has no library to build for the page`);
  return {
    root,
    name: found.name,
    artifact: library.name.replaceAll("-", "_"),
    manifest,
    workspaceRoot: metadata.workspace_root,
    lockfile: join(metadata.workspace_root, "Cargo.lock"),
    targetDir: metadata.target_directory,
    webDir: join(root, "web"),
    pkgDir: join(root, "web", "pkg"),
    // The project's own files, read by name (saya-run's `files::read`; the additions plan,
    // checkpoint 5): served beside the page by `saya serve`, copied there by `saya build`.
    assetsDir: join(root, "assets"),
    webAssetsDir: join(root, "web", "assets"),
  };
}

/** The project in `dir`, asking cargo for its workspace (`cargo metadata`, a fraction of a second). */
export function readProject(dir) {
  const manifest = join(resolve(dir), "Cargo.toml");
  if (!existsSync(manifest))
    throw new Error(`no Cargo.toml in ${resolve(dir)}: not a saya project`);
  const result = spawnSync(
    "cargo",
    ["metadata", "--format-version", "1", "--no-deps", "--manifest-path", manifest],
    { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 },
  );
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`cargo metadata failed:\n${result.stderr}`);
  return projectFrom(JSON.parse(result.stdout), dir);
}

/** The wasm-bindgen version the project's lockfile resolves, which its CLI must match. */
export function bindgenVersionOf(project) {
  if (!existsSync(project.lockfile)) return undefined;
  return lockedVersion(readFileSync(project.lockfile, "utf8"), "wasm-bindgen");
}

/**
 * Copies the project's `assets/` beside its page, to `web/assets/`, where the page fetches its
 * files by name: what was there is replaced, and a dotfile is left behind. Whether it copied (a
 * project without the folder has nothing to carry).
 */
export function copyAssets(project) {
  if (!existsSync(project.assetsDir)) return false;
  rmSync(project.webAssetsDir, { recursive: true, force: true });
  cpSync(project.assetsDir, project.webAssetsDir, {
    recursive: true,
    filter: (source) => !basename(source).startsWith("."),
  });
  return true;
}

/** Builds the project's library into its page's module, `web/pkg/<artifact>.js`. */
export function buildProject(project, { profile = "dev", stdio = "pipe" } = {}) {
  return buildWasm({
    cwd: project.root,
    manifest: project.manifest,
    targetDir: project.targetDir,
    profile,
    stdio,
    lib: true,
    bindgenVersion: bindgenVersionOf(project),
    modules: [{ crate: project.name, artifact: project.artifact, outDir: project.pkgDir }],
  });
}
