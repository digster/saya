// @saya/tools/project: a saya project as the command finds it (graphics library plan, checkpoint 6).
//
// A project is a folder with a crate (its Cargo.toml, a library cargo can build as a cdylib for
// the page) and its page (`web/`, the module written to `web/pkg/`). The crate may be a member of
// a larger workspace, as saya's example is of Rubirium's, so cargo is asked where the workspace's
// lockfile and target folder are rather than assuming them.

import { spawnSync } from "node:child_process";
import { cpSync, existsSync, readFileSync, rmSync } from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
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

/**
 * The folders of the local crates `manifest`'s package builds on, from `cargo metadata`'s answer
 * with the dependencies (`metadata`): the package itself first, then every package it reaches
 * through a normal or a build script's dependency, depth first, that has no source (a path
 * dependency, a sibling in its workspace or saya's own crates under `--local`). A dependency only
 * for tests and examples doesn't build the page, so it isn't followed. Just the package's own
 * folder when cargo doesn't list it.
 */
export function localCrates(metadata, manifest) {
  const wanted = resolve(manifest);
  const start = metadata.packages.find((p) => resolve(p.manifest_path) === wanted);
  if (!start) return [dirname(wanted)];
  const packages = new Map(metadata.packages.map((p) => [p.id, p]));
  const nodes = new Map((metadata.resolve?.nodes ?? []).map((node) => [node.id, node]));
  const seen = new Set();
  const order = [];
  const visit = (id) => {
    if (seen.has(id)) return;
    seen.add(id);
    order.push(id);
    for (const dep of nodes.get(id)?.deps ?? []) {
      if (dep.dep_kinds.some((k) => k.kind !== "dev")) visit(dep.pkg);
    }
  };
  visit(start.id);
  return order
    .map((id) => packages.get(id))
    .filter((p) => p !== undefined && (p.source === null || p.source === undefined))
    .map((p) => dirname(resolve(p.manifest_path)));
}

/**
 * The local crates `project`'s page build reads ({@link localCrates}), asking cargo with the
 * dependencies resolved for the page's target (slower than `readProject`'s question: a second or
 * two). Throws when cargo can't answer.
 */
export function readLocalCrates(project) {
  const result = spawnSync(
    "cargo",
    [
      "metadata",
      "--format-version",
      "1",
      "--filter-platform",
      "wasm32-unknown-unknown",
      "--manifest-path",
      project.manifest,
    ],
    { encoding: "utf8", maxBuffer: 256 * 1024 * 1024 },
  );
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`cargo metadata failed:\n${result.stderr}`);
  return localCrates(JSON.parse(result.stdout), project.manifest);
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
