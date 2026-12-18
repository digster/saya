// @saya/tools/serve: a saya project's page, served as it is (graphics library plan, checkpoint 6;
// it was the example's `tests/example.ts`).
//
// A project's page has no build step: `web/index.html`, its own scripts, and the module the build
// writes to `web/pkg/`. The page runner's script and the WebGPU fill (`@saya/run`) are served
// beside it at `/saya-run/`, from the package itself, so a page imports `./saya-run/runner.js`
// and nothing is copied. The project's `assets/` is served at `/assets/`, where its page fetches
// its files by name (the additions plan, checkpoint 5). Files only, from localhost, never above a
// served folder.
//
// Watching, a save to the crate, or to a local crate its build reads, rebuilds the module and
// every open page reloads; a save to the page's own files reloads it. Pages hear it over
// server-sent events (`/__saya/events`) through a small script the server adds to each HTML page
// it serves (`/__saya/reload.js`), which also shows a failed build's errors over the page until
// the next good one. Not watching, pages are served exactly as they are on disk.

import { existsSync, readFileSync, statSync, watch } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { dirname, extname, join, normalize, relative, resolve, sep } from "node:path";
import { buildProject, readLocalCrates } from "./project.js";
import { coalesce, watchRust } from "./watch.js";

/** The port a page is served on unless asked for another. */
export const DEFAULT_PORT = 5180;
/** Where pages hear of a rebuild, and the script that listens. */
export const EVENTS_PATH = "/__saya/events";
export const RELOAD_PATH = "/__saya/reload.js";
/** Where `@saya/run`'s folder is served beside a page. */
export const RUNNER_MOUNT = "/saya-run/";
/** Where the project's `assets/` is served beside a page, as `saya build` copies it there. */
export const ASSETS_MOUNT = "/assets/";

/** The content type a file is served with; a module must be `application/wasm` to stream. */
export function contentType(path) {
  const types = {
    ".html": "text/html; charset=utf-8",
    ".js": "text/javascript; charset=utf-8",
    ".mjs": "text/javascript; charset=utf-8",
    ".wasm": "application/wasm",
    ".json": "application/json",
    ".css": "text/css; charset=utf-8",
    ".png": "image/png",
    ".jpg": "image/jpeg",
    ".jpeg": "image/jpeg",
    ".glb": "model/gltf-binary",
  };
  return types[extname(path)] ?? "application/octet-stream";
}

/** The file a request's path names under `dir`, or undefined if it would leave `dir`. */
export function fileFor(dir, urlPath) {
  let path;
  try {
    path = decodeURIComponent(urlPath.split("?")[0] ?? "/");
  } catch {
    return undefined;
  }
  const relativePath = path.endsWith("/") ? `${path}index.html` : path;
  const file = normalize(join(dir, relativePath));
  return file === dir || file.startsWith(dir + sep) ? file : undefined;
}

/**
 * The file a request's path names: under the mount it starts with (`mounts`, a path's prefix to
 * its folder, the path's rest under it), else under `dir`; undefined if it would leave either.
 */
export function fileForRequest(dir, mounts, urlPath) {
  for (const [prefix, folder] of Object.entries(mounts)) {
    if (urlPath.startsWith(prefix)) return fileFor(folder, `/${urlPath.slice(prefix.length)}`);
  }
  return fileFor(dir, urlPath);
}

/** `@saya/run`'s folder, which a page imports the runner and the fill from. */
export function runnerFolder() {
  return dirname(createRequire(import.meta.url).resolve("@saya/run"));
}

/** `html` with the reload's script added, in its head where there is one. */
export function withReload(html) {
  const tag = `<script type="module" src="${RELOAD_PATH}"></script>`;
  return html.includes("</head>")
    ? html.replace("</head>", `  ${tag}\n</head>`)
    : `${tag}\n${html}`;
}

/** What a page runs to hear of rebuilds: a reload after a good one, the errors after a bad one. */
export const RELOAD_SCRIPT = `// saya serve's reload (@saya/tools): a page reloads after a rebuild, and shows a failed one.
const events = new EventSource(${JSON.stringify(EVENTS_PATH)});
events.addEventListener("reload", () => location.reload());
events.addEventListener("failed", (event) => {
  const { message, output } = JSON.parse(event.data);
  console.error("saya: " + message + "\\n" + output);
  let panel = document.getElementById("saya-build-failed");
  if (!panel) {
    panel = document.createElement("pre");
    panel.id = "saya-build-failed";
    panel.style.cssText =
      "position:fixed;inset:0;margin:0;padding:16px;overflow:auto;z-index:2147483647;" +
      "background:rgba(20,8,8,0.94);color:#ffd2cc;font:12px/1.5 ui-monospace,monospace;white-space:pre-wrap";
    document.body.append(panel);
  }
  panel.textContent = "saya: " + message + "\\n\\n" + output;
});
`;

/**
 * A server for the page in `dir`, with `mounts` beside it (a path's prefix to a folder). With
 * `reload`, HTML pages get the reload's script and `send` reaches every page that's open.
 */
export function createPageServer({ dir, mounts = {}, reload = false }) {
  const root = resolve(dir);
  const folders = Object.fromEntries(
    Object.entries(mounts).map(([prefix, folder]) => [prefix, resolve(folder)]),
  );
  const listeners = new Set();
  /** The last thing sent, for a page that opens after it (a failure stays until a good build). */
  let last;

  const server = createServer((request, response) => {
    const path = (request.url ?? "/").split("?")[0] ?? "/";
    if (reload && path === EVENTS_PATH) {
      response.writeHead(200, {
        "content-type": "text/event-stream",
        "cache-control": "no-store",
        connection: "keep-alive",
      });
      response.write(": saya\n\n");
      if (last?.event === "failed") response.write(last.text);
      listeners.add(response);
      request.on("close", () => listeners.delete(response));
      return;
    }
    if (reload && path === RELOAD_PATH) {
      response.writeHead(200, { "content-type": contentType(".js"), "cache-control": "no-store" });
      response.end(RELOAD_SCRIPT);
      return;
    }
    const file = fileForRequest(root, folders, request.url ?? "/");
    if (!file) {
      response.writeHead(403).end();
      return;
    }
    try {
      if (!statSync(file).isFile()) throw new Error("not a file");
      const type = contentType(file);
      const body = readFileSync(file);
      response.writeHead(200, { "content-type": type, "cache-control": "no-store" });
      response.end(reload && extname(file) === ".html" ? withReload(body.toString("utf8")) : body);
    } catch {
      response.writeHead(404, { "content-type": "text/plain" }).end("not found");
    }
  });

  return {
    server,
    /** Starts listening on `port` at `host`; resolves with the port (0 asks for any). */
    listen(port, host = "127.0.0.1") {
      return new Promise((resolvePort, reject) => {
        server.once("error", reject);
        server.listen(port, host, () => resolvePort(server.address().port));
      });
    },
    /** Tells every open page `event` with `data`. */
    send(event, data = {}) {
      const text = `event: ${event}\ndata: ${JSON.stringify(data)}\n\n`;
      last = { event, text };
      for (const listener of listeners) listener.write(text);
    },
    /** How many pages are listening. */
    get listening() {
      return listeners.size;
    },
    close() {
      for (const listener of listeners) listener.end();
      listeners.clear();
      return new Promise((done) => server.close(() => done()));
    },
  };
}

/** A failure as a page shows it: its message and the tools' output. */
function describe(e) {
  return { message: e instanceof Error ? e.message : String(e), output: e?.output ?? "" };
}

/**
 * Builds `project`'s module and serves its page on `port`, with `@saya/run` beside it. With
 * `watch`, a save to the crate rebuilds and reloads open pages, and a save to the page reloads
 * them. `log` hears what happens. Resolves once it's listening, with what stops it.
 */
export async function serveProject(
  project,
  {
    port = DEFAULT_PORT,
    host = "127.0.0.1",
    profile = "dev",
    watch: watching = true,
    log = {},
  } = {},
) {
  const info = log.info ?? (() => {});
  const error = log.error ?? (() => {});

  let failure;
  try {
    const built = await buildProject(project, { profile, stdio: "inherit" });
    info(`built ${project.name} (${built.profile}) in ${built.durationMs} ms`);
  } catch (e) {
    // Without a watcher nothing would fix it: stop. Watching, serve, show it, and wait for a save.
    if (!watching) throw e;
    failure = describe(e);
    error(`${failure.message}\n${failure.output}`);
  }

  const page = createPageServer({
    dir: project.webDir,
    mounts: { [RUNNER_MOUNT]: runnerFolder(), [ASSETS_MOUNT]: project.assetsDir },
    reload: watching,
  });
  const listening = await page.listen(port, host);
  if (failure) page.send("failed", failure);
  info(`${project.name}: http://localhost:${listening}/${watching ? ", rebuilt on a save" : ""}`);

  const stops = [];
  if (watching) {
    const rebuild = coalesce(
      async () => {
        info(`rebuilding ${project.name}…`);
        const built = await buildProject(project, { profile, stdio: "pipe" });
        info(`rebuilt in ${built.durationMs} ms; reloading ${page.listening} page(s)`);
        page.send("reload");
      },
      120,
      (e) => {
        const failed = describe(e);
        error(`${failed.message}\n${failed.output}`);
        page.send("failed", failed);
      },
    );
    // The project's own crate, every local crate its build reads (a sibling in its workspace,
    // saya's own crates under `--local`) and its workspace's manifest and lockfile. Without
    // cargo's answer, its own crate alone, said.
    let crates = [];
    try {
      crates = [...readLocalCrates(project), project.workspaceRoot];
    } catch (e) {
      error(`watching ${project.name}'s own folder only: ${describe(e).message}`);
    }
    stops.push(
      watchRust(project.root, () => rebuild.trigger(), crates),
      { close: () => rebuild.cancel() },
    );
    // The page's own files reload it as they are; its module (pkg/) only after a whole build.
    const reloadPage = coalesce(
      async () => page.send("reload"),
      60,
      () => {},
    );
    const pageWatcher = watch(project.webDir, { recursive: true }, (_event, name) => {
      const rel = name ? relative(project.webDir, join(project.webDir, name.toString())) : "";
      if (rel && rel.split(sep)[0] !== "pkg") reloadPage.trigger();
    });
    stops.push(pageWatcher, { close: () => reloadPage.cancel() });
    // So do its files: a picture saved again is fetched again.
    if (existsSync(project.assetsDir)) {
      stops.push(watch(project.assetsDir, { recursive: true }, () => reloadPage.trigger()));
    }
  }
  return {
    port: listening,
    async close() {
      for (const stop of stops) stop.close();
      await page.close();
    },
  };
}
