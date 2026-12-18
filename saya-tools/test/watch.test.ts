// @saya/tools/watch: the coalescing (moved with it from the lab's dev server), which saves
// count as a crate's sources, and what's watched.

import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";
import { coalesce, isRustSource, rustWatchPaths, watchRust } from "../watch.js";

const tick = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

describe("coalesce", () => {
  it("collapses a burst of triggers into one run", async () => {
    const task = vi.fn<() => Promise<void>>(async () => {});
    const runner = coalesce(task, 10, () => {});
    for (let i = 0; i < 5; i++) runner.trigger();
    await runner.idle();
    expect(task).toHaveBeenCalledTimes(1);
  });

  it("runs once more when triggered mid-run, never concurrently", async () => {
    let active = 0;
    let maxActive = 0;
    const task = vi.fn<() => Promise<void>>(async () => {
      active++;
      maxActive = Math.max(maxActive, active);
      await tick(30);
      active--;
    });
    const runner = coalesce(task, 5, () => {});
    runner.trigger();
    await tick(15); // first run is now in flight
    runner.trigger();
    runner.trigger();
    await runner.idle();
    expect(task).toHaveBeenCalledTimes(2);
    expect(maxActive).toBe(1);
  });

  it("reports failures and still runs the queued re-run", async () => {
    const errors: unknown[] = [];
    let calls = 0;
    const runner = coalesce(
      async () => {
        calls++;
        await tick(20);
        if (calls === 1) throw new Error("cargo failed");
      },
      5,
      (error) => errors.push(error),
    );
    runner.trigger();
    await tick(10);
    runner.trigger();
    await runner.idle();
    expect(calls).toBe(2);
    expect(errors).toHaveLength(1);
  });

  it("cancel drops a pending run", async () => {
    const task = vi.fn<() => Promise<void>>(async () => {});
    const runner = coalesce(task, 20, () => {});
    runner.trigger();
    runner.cancel();
    await tick(40);
    expect(task).not.toHaveBeenCalled();
  });
});

/** Folders made for a test, removed after it. */
const made: string[] = [];
afterEach(() => {
  for (const dir of made.splice(0)) rmSync(dir, { recursive: true, force: true });
});

/** A folder with `files` (paths under it, their text) written. */
function folder(files: Record<string, string>): string {
  const root = mkdtempSync(join(tmpdir(), "saya-watch-"));
  made.push(root);
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(join(root, path, ".."), { recursive: true });
    writeFileSync(join(root, path), text);
  }
  return root;
}

describe("a crate's sources", () => {
  it("are Rust, manifests, the lockfile and shaders, never cargo's output or anything else", () => {
    const root = "/repo/core";
    expect(isRustSource(root, "/repo/core/game-core/src/sim.rs")).toBe(true);
    expect(isRustSource(root, "/repo/core/game-wasm/Cargo.toml")).toBe(true);
    expect(isRustSource(root, "/repo/core/Cargo.lock")).toBe(true);
    expect(isRustSource(root, "/repo/core/game-render/shaders/cube/shell.wesl")).toBe(true);
    expect(isRustSource(root, "/repo/core/saya-wgsl/shaders/plain.wgsl")).toBe(true);
    expect(isRustSource(root, "/repo/core/game-render/tests/fingerprints.txt")).toBe(false);
    expect(isRustSource(root, "/repo/core/target/debug/build/x.rs")).toBe(false);
    expect(isRustSource(root, "/repo/core/fixtures/golden.json")).toBe(false);
    expect(isRustSource(root, "/repo/lab/viewer/src/main.ts")).toBe(false);
    expect(isRustSource(root, "/repo/core")).toBe(false);
  });

  it("are watched in a workspace's crates, and in a crate that is its own workspace", () => {
    const workspace = folder({
      "Cargo.toml": "[workspace]",
      "Cargo.lock": "",
      "a/Cargo.toml": "",
      "a/src/lib.rs": "",
      "a/shaders/x.wesl": "",
      "b/Cargo.toml": "",
      "b/src/lib.rs": "",
      "b/build.rs": "",
      "target/debug/Cargo.toml": "",
      "notes/readme.md": "",
    });
    expect(rustWatchPaths(workspace)).toEqual([
      join(workspace, "Cargo.toml"),
      join(workspace, "Cargo.lock"),
      join(workspace, "a", "Cargo.toml"),
      join(workspace, "a", "src"),
      join(workspace, "a", "shaders"),
      join(workspace, "b", "Cargo.toml"),
      join(workspace, "b", "src"),
      join(workspace, "b", "build.rs"),
    ]);
    const crate = folder({
      "Cargo.toml": "",
      "src/lib.rs": "",
      "shaders/s.wesl": "",
      "web/main.js": "",
    });
    expect(rustWatchPaths(crate)).toEqual([
      join(crate, "Cargo.toml"),
      join(crate, "src"),
      join(crate, "shaders"),
    ]);
  });

  it("are heard when saved, and the page's files aren't", async () => {
    const crate = folder({
      "Cargo.toml": "",
      "src/lib.rs": "",
      "shaders/s.wesl": "",
      "web/main.js": "",
    });
    const heard: string[] = [];
    const watcher = watchRust(crate, (file) => heard.push(file));
    try {
      writeFileSync(join(crate, "web", "main.js"), "// a page's save");
      writeFileSync(join(crate, "src", "lib.rs"), "// a save");
      writeFileSync(join(crate, "shaders", "s.wesl"), "// a shader's save");
      await vi.waitFor(() => {
        expect(heard).toContain(join(crate, "src", "lib.rs"));
        expect(heard).toContain(join(crate, "shaders", "s.wesl"));
      });
      expect(heard.some((file) => file.includes(join("web", "main.js")))).toBe(false);
    } finally {
      watcher.close();
    }
  });

  // soccer-sim's `game/` depends on `sim/` and `figure/` beside it: a save in either rebuilt
  // nothing, as only the project's own folder was watched.
  it("are heard in the local crates the project's build reads, beside it", async () => {
    const workspace = folder({
      "Cargo.toml": "[workspace]",
      "Cargo.lock": "",
      "game/Cargo.toml": "",
      "game/src/lib.rs": "",
      "sim/Cargo.toml": "",
      "sim/src/lib.rs": "",
      "sim/target/debug/out.rs": "",
      "figure/Cargo.toml": "",
      "figure/shaders/body.wesl": "",
      "notes/Cargo.toml": "",
    });
    const game = join(workspace, "game");
    const crates = [game, join(workspace, "sim"), join(workspace, "figure")];
    expect(rustWatchPaths(game, crates)).toEqual([
      join(game, "Cargo.toml"),
      join(game, "src"),
      join(workspace, "sim", "Cargo.toml"),
      join(workspace, "sim", "src"),
      join(workspace, "figure", "Cargo.toml"),
      join(workspace, "figure", "shaders"),
    ]);
    const heard: string[] = [];
    const watcher = watchRust(game, (file) => heard.push(file), crates);
    try {
      writeFileSync(join(workspace, "notes", "Cargo.toml"), "# not read by the game's build");
      writeFileSync(join(workspace, "sim", "target", "debug", "out.rs"), "// cargo's output");
      writeFileSync(join(workspace, "sim", "src", "lib.rs"), "// a sibling's save");
      writeFileSync(join(workspace, "figure", "shaders", "body.wesl"), "// its shader's save");
      await vi.waitFor(() => {
        expect(heard).toContain(join(workspace, "sim", "src", "lib.rs"));
        expect(heard).toContain(join(workspace, "figure", "shaders", "body.wesl"));
      });
      expect(heard.some((file) => file.includes("notes") || file.includes("target"))).toBe(false);
    } finally {
      watcher.close();
    }
  });
});
