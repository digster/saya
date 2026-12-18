// @saya/tools/project: a project as cargo describes it, a member of a workspace or its own.

import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { parsePinnedVersion } from "../build.js";
import {
  bindgenVersionOf,
  copyAssets,
  localCrates,
  projectFrom,
  readLocalCrates,
  readProject,
} from "../project.js";

/** A test that runs cargo: its first call on a cold machine can take longer than Vitest's 5 s. */
const CARGO_TIMEOUT = 60_000;

/** This checkout: saya's workspace. */
const SAYA = join(import.meta.dirname, "..", "..");

/** What `cargo metadata` says of a workspace with these packages. */
function metadata(packages: { name: string; dir: string; kinds?: string[] }[]) {
  return {
    workspace_root: "/w",
    target_directory: "/w/target",
    packages: packages.map(({ name, dir, kinds = ["cdylib", "rlib"] }) => ({
      name,
      manifest_path: join(dir, "Cargo.toml"),
      targets: [
        { name: name.replaceAll("-", "_"), kind: kinds },
        { name, kind: ["bin"] },
      ],
    })),
  };
}

describe("a project", () => {
  it("is the package whose manifest is its folder's, its module named for its library", () => {
    const project = projectFrom(
      metadata([
        { name: "orbit-core", dir: "/w/core" },
        { name: "orbit", dir: "/w/orbit" },
      ]),
      "/w/orbit",
    );
    expect(project).toEqual({
      root: "/w/orbit",
      name: "orbit",
      artifact: "orbit",
      manifest: "/w/orbit/Cargo.toml",
      workspaceRoot: "/w",
      lockfile: "/w/Cargo.lock",
      targetDir: "/w/target",
      webDir: "/w/orbit/web",
      pkgDir: "/w/orbit/web/pkg",
      assetsDir: "/w/orbit/assets",
      webAssetsDir: "/w/orbit/web/assets",
    });
  });

  it("says why a folder isn't one", () => {
    expect(() => projectFrom(metadata([{ name: "a", dir: "/w/a" }]), "/w/b")).toThrow(
      /isn't a package/,
    );
    expect(() =>
      projectFrom(metadata([{ name: "tool", dir: "/w/tool", kinds: ["bin"] }]), "/w/tool"),
    ).toThrow(/no library/);
    expect(() => readProject(join(SAYA, "saya-tools"))).toThrow(/no Cargo.toml/);
  });

  it(
    "finds saya's example in saya's workspace, with its lockfile's wasm-bindgen",
    () => {
      const example = readProject(join(SAYA, "saya-example"));
      expect(example.name).toBe("saya-example");
      expect(example.artifact).toBe("saya_example");
      // cargo's builds go to the workspace's target folder unless this machine says elsewhere.
      expect(example.targetDir).toBe(process.env["CARGO_TARGET_DIR"] ?? join(SAYA, "target"));
      expect(example.lockfile).toBe(join(SAYA, "Cargo.lock"));
      expect(example.pkgDir).toBe(join(SAYA, "saya-example", "web", "pkg"));
      expect(bindgenVersionOf(example)).toBe(
        parsePinnedVersion(readFileSync(join(SAYA, "Cargo.toml"), "utf8")),
      );
    },
    CARGO_TIMEOUT,
  );

  it("carries its assets beside its page, replacing what was there, dotfiles left behind", () => {
    const root = mkdtempSync(join(tmpdir(), "saya-assets-"));
    try {
      const project = projectFrom(metadata([{ name: "orbit", dir: root }]), root);
      expect(copyAssets(project)).toBe(false);
      mkdirSync(join(root, "assets", "textures"), { recursive: true });
      writeFileSync(join(root, "assets", "textures", "ground.jpg"), "jpeg");
      writeFileSync(join(root, "assets", ".DS_Store"), "finder");
      mkdirSync(join(root, "web", "assets"), { recursive: true });
      writeFileSync(join(root, "web", "assets", "stale.png"), "old");
      expect(copyAssets(project)).toBe(true);
      expect(readFileSync(join(root, "web", "assets", "textures", "ground.jpg"), "utf8")).toBe(
        "jpeg",
      );
      expect(existsSync(join(root, "web", "assets", "stale.png"))).toBe(false);
      expect(existsSync(join(root, "web", "assets", ".DS_Store"))).toBe(false);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });
});

/** What `cargo metadata` (with the dependencies) says of a workspace: packages and their edges. */
function resolved(
  packages: { id: string; dir?: string; deps?: { id: string; kinds: (string | null)[] }[] }[],
) {
  return {
    workspace_root: "/w",
    target_directory: "/w/target",
    packages: packages.map(({ id, dir }) => ({
      id,
      name: id,
      manifest_path: dir ? join(dir, "Cargo.toml") : `/registry/${id}/Cargo.toml`,
      source: dir ? null : "registry+https://github.com/rust-lang/crates.io-index",
      targets: [],
    })),
    resolve: {
      nodes: packages.map(({ id, deps = [] }) => ({
        id,
        deps: deps.map((dep) => ({
          name: dep.id,
          pkg: dep.id,
          dep_kinds: dep.kinds.map((kind) => ({ kind, target: null })),
        })),
      })),
    },
  };
}

describe("the local crates a project's build reads", () => {
  it("are the project and the path dependencies it reaches, build scripts' too, never a dev's", () => {
    const metadata = resolved([
      {
        id: "game",
        dir: "/w/game",
        deps: [
          { id: "sim", kinds: [null] },
          { id: "glam", kinds: [null] },
          { id: "joiner", kinds: ["build"] },
          { id: "probe", kinds: ["dev"] },
        ],
      },
      { id: "sim", dir: "/w/sim", deps: [{ id: "figure", kinds: [null, "dev"] }] },
      { id: "figure", dir: "/w/figure", deps: [{ id: "glam", kinds: [null] }] },
      { id: "joiner", dir: "/w/joiner" },
      { id: "probe", dir: "/w/probe" },
      { id: "glam", deps: [] },
      { id: "other", dir: "/w/other" },
    ]);
    expect(localCrates(metadata, "/w/game/Cargo.toml")).toEqual([
      "/w/game",
      "/w/sim",
      "/w/figure",
      "/w/joiner",
    ]);
  });

  it("are none but the project when cargo knows nothing else of it", () => {
    expect(localCrates(resolved([{ id: "game", dir: "/w/game" }]), "/w/game/Cargo.toml")).toEqual([
      "/w/game",
    ]);
  });

  it(
    "are, for saya's example, saya's crates it builds on and not the walk",
    () => {
      const example = readProject(join(SAYA, "saya-example"));
      const crates = readLocalCrates(example);
      expect(crates[0]).toBe(join(SAYA, "saya-example"));
      for (const crate of ["saya-gfx", "saya-run", "saya-wgsl", "saya-post", "saya-view"]) {
        expect(crates).toContain(join(SAYA, crate));
      }
      expect(crates).not.toContain(join(SAYA, "saya-walk"));
    },
    CARGO_TIMEOUT,
  );
});
