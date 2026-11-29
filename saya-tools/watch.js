// @saya/tools/watch: rebuilding on a save (graphics library plan, checkpoint 6; the coalescing
// and the source filter were the lab's, `lab/dev-server/src/coalesce.ts` and `plugin.ts`).
//
// A save under a Rust workspace or crate rebuilds its page's module. What counts as a source is
// Rust, a manifest, the lockfile and shaders (which a build script joins into the module), never
// cargo's own `target/`. An editor's save-all fires a burst of events, each of which would start
// a full cargo build, so builds are coalesced: a burst settles first, two never run at once, and
// a save during a build queues exactly one more, so the last change is always built.

import { existsSync, readdirSync, statSync, watch } from "node:fs";
import { join, relative, sep } from "node:path";

/**
 * Wraps `task` so bursts of `trigger()` collapse into as few runs as possible: it waits
 * `settleMs` for a burst to settle, never runs two at once, and runs once more after a run that
 * was triggered meanwhile. A failed run goes to `onError` and doesn't stop a queued one.
 */
export function coalesce(task, settleMs, onError) {
  let timer;
  let running;
  let rerun = false;

  const start = () => {
    timer = undefined;
    if (running) {
      rerun = true;
      return;
    }
    running = (async () => {
      try {
        do {
          rerun = false;
          // A failed run is reported, not thrown, so a queued re-run still happens.
          await task().catch(onError);
        } while (rerun);
      } finally {
        running = undefined;
      }
    })();
  };

  return {
    trigger() {
      if (timer !== undefined) clearTimeout(timer);
      timer = setTimeout(start, settleMs);
    },
    async idle() {
      // Re-check after every wait: a run can queue another, and a trigger can land mid-wait.
      for (;;) {
        if (running) await running;
        else if (timer !== undefined) await new Promise((resolve) => setTimeout(resolve, settleMs));
        else return;
      }
    },
    cancel() {
      if (timer !== undefined) clearTimeout(timer);
      timer = undefined;
    },
  };
}

/** The folders of a crate that hold its sources, beside its manifest. */
const CRATE_SOURCES = ["src", "build.rs", "shaders"];

/**
 * Whether a change to `file` should rebuild the module of the workspace or crate at `root`: Rust,
 * a manifest, the lockfile or a shader, anywhere under `root` but cargo's `target/`.
 */
export function isRustSource(root, file) {
  const rel = relative(root, file);
  if (rel === "" || rel.startsWith("..") || rel.split(sep)[0] === "target") return false;
  return (
    rel.endsWith(".rs") ||
    rel.endsWith(".wesl") ||
    rel.endsWith(".wgsl") ||
    rel.endsWith("Cargo.toml") ||
    rel === "Cargo.lock"
  );
}

/** The crates at `root`: itself, if it's one, and each folder beside it holding a manifest. */
function cratesAt(root) {
  const crates = existsSync(join(root, "src")) ? [root] : [];
  for (const entry of readdirSync(root, { withFileTypes: true })) {
    const dir = join(root, entry.name);
    if (entry.isDirectory() && entry.name !== "target" && existsSync(join(dir, "Cargo.toml"))) {
      crates.push(dir);
    }
  }
  return crates;
}

/**
 * What to watch for a save under `root`: its manifest and lockfile, and each crate's manifest,
 * `src/`, build script and `shaders/`. Never `target/`. For a watcher that takes a list (Vite's).
 */
export function rustWatchPaths(root) {
  const paths = [join(root, "Cargo.toml")];
  if (existsSync(join(root, "Cargo.lock"))) paths.push(join(root, "Cargo.lock"));
  for (const crate of cratesAt(root)) {
    if (crate !== root) paths.push(join(crate, "Cargo.toml"));
    for (const name of CRATE_SOURCES) {
      if (existsSync(join(crate, name))) paths.push(join(crate, name));
    }
  }
  return paths;
}

/**
 * Calls `onChange(file)` for each save of a source under `root` (see {@link isRustSource}), with
 * Node's own watcher: each crate's folder for its manifest and build script, and its `src/` and
 * `shaders/` throughout. Returns what stops it.
 */
export function watchRust(root, onChange) {
  const watchers = [];
  const listen = (dir, recursive) => {
    watchers.push(
      watch(dir, { recursive }, (_event, name) => {
        if (!name) return;
        const file = join(dir, name.toString());
        if (isRustSource(root, file)) onChange(file);
      }),
    );
  };
  listen(root, false);
  for (const crate of cratesAt(root)) {
    if (crate !== root) listen(crate, false);
    for (const name of ["src", "shaders"]) {
      const dir = join(crate, name);
      if (existsSync(dir) && statSync(dir).isDirectory()) listen(dir, true);
    }
  }
  return {
    close() {
      for (const watcher of watchers) watcher.close();
    },
  };
}
