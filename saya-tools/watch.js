// @saya/tools/watch: rebuilding on a save (graphics library plan, checkpoint 6; the coalescing
// and the source filter were the lab's, `lab/dev-server/src/coalesce.ts` and `plugin.ts`).
//
// A save under a Rust workspace or crate, or in a local crate beside it that its build reads,
// rebuilds its page's module. What counts as a source is
// Rust, a manifest, the lockfile and shaders (which a build script joins into the module), never
// cargo's own `target/`. An editor's save-all fires a burst of events, each of which would start
// a full cargo build, so builds are coalesced: a burst settles first, two never run at once, and
// a save during a build queues exactly one more, so the last change is always built.

import { existsSync, readdirSync, statSync, watch } from "node:fs";
import { join, relative, resolve as absolute, sep } from "node:path";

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
 * The crates watched for `root`: those at `root` ({@link cratesAt}), then each of `crates` that
 * exists (the local crates the project's build reads, wherever they are: `project.js`'s
 * `localCrates`), each once.
 */
function watchedCrates(root, crates) {
  const all = [];
  for (const crate of [...cratesAt(root), ...crates.map((c) => absolute(c))]) {
    if (!all.includes(crate) && existsSync(crate)) all.push(crate);
  }
  return all;
}

/**
 * What to watch for a save under `root` or in `crates` beside it: `root`'s manifest and lockfile,
 * and each crate's manifest (and lockfile, a workspace root's), `src/`, build script and
 * `shaders/`. Never `target/`. For a watcher that takes a list (Vite's).
 */
export function rustWatchPaths(root, crates = []) {
  const paths = [join(root, "Cargo.toml")];
  if (existsSync(join(root, "Cargo.lock"))) paths.push(join(root, "Cargo.lock"));
  for (const crate of watchedCrates(root, crates)) {
    if (crate !== root) {
      paths.push(join(crate, "Cargo.toml"));
      if (existsSync(join(crate, "Cargo.lock"))) paths.push(join(crate, "Cargo.lock"));
    }
    for (const name of CRATE_SOURCES) {
      if (existsSync(join(crate, name))) paths.push(join(crate, name));
    }
  }
  return paths;
}

/**
 * Calls `onChange(file)` for each save of a source (see {@link isRustSource}) under `root` or in
 * one of `crates`, the local crates beside it that its build reads (soccer-sim's game builds on
 * its simulation crate beside it; saya's example, on saya's own crates). Node's own watcher: each
 * crate's folder for its manifest and build script, and its `src/` and `shaders/` throughout.
 * Returns what stops it.
 */
export function watchRust(root, onChange, crates = []) {
  const watchers = [];
  const listen = (dir, recursive, base) => {
    watchers.push(
      watch(dir, { recursive }, (_event, name) => {
        if (!name) return;
        const file = join(dir, name.toString());
        if (isRustSource(base, file)) onChange(file);
      }),
    );
  };
  listen(root, false, root);
  for (const crate of watchedCrates(root, crates)) {
    if (crate !== root) listen(crate, false, crate);
    for (const name of ["src", "shaders"]) {
      const dir = join(crate, name);
      if (existsSync(dir) && statSync(dir).isDirectory()) listen(dir, true, crate);
    }
  }
  return {
    close() {
      for (const watcher of watchers) watcher.close();
    },
  };
}
