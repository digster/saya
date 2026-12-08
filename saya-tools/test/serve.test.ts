// @saya/tools/serve: which file a request names, and the page server with its reload.

import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve, sep } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import {
  ASSETS_MOUNT,
  contentType,
  createPageServer,
  EVENTS_PATH,
  fileFor,
  fileForRequest,
  RELOAD_PATH,
  runnerFolder,
  withReload,
  type PageServer,
} from "../serve.js";

const CORE = join(import.meta.dirname, "..", "..");

describe("which file a request names", () => {
  it("is under the page's folder or a mount's, never above either", () => {
    const dir = resolve("/srv/web");
    const runner = resolve("/srv/run");
    const mounts = { "/saya-run/": runner };
    expect(fileFor(dir, "/")).toBe(join(dir, "index.html"));
    expect(fileFor(dir, "/pkg/orbit.js?v=2")).toBe(join(dir, "pkg", "orbit.js"));
    expect(fileFor(dir, "/../secret")).toBeUndefined();
    expect(fileFor(dir, "/%2e%2e/secret")).toBeUndefined();
    expect(fileFor(dir, "/%E0%A4%A")).toBeUndefined();
    expect(fileForRequest(dir, mounts, "/saya-run/runner.js")).toBe(join(runner, "runner.js"));
    expect(fileForRequest(dir, mounts, "/main.js")).toBe(join(dir, "main.js"));
    expect(fileForRequest(dir, mounts, "/saya-run/../web/main.js")).toBeUndefined();
    expect(fileFor(dir, "/main.js")?.startsWith(dir + sep)).toBe(true);
  });

  it("is served as what it is, a module as application/wasm so it streams", () => {
    expect(contentType("a.wasm")).toBe("application/wasm");
    expect(contentType("a.js")).toMatch(/^text\/javascript/);
    expect(contentType("a.html")).toMatch(/^text\/html/);
    expect(contentType("a.bin")).toBe("application/octet-stream");
  });

  it("serves the runner and the fill from @saya/run itself", () => {
    expect(runnerFolder()).toBe(join(CORE, "saya-run", "web"));
  });
});

describe("the page's reload", () => {
  it("adds its script to a page's head, or before a page with none", () => {
    expect(withReload("<html><head><title>t</title></head><body></body></html>")).toBe(
      `<html><head><title>t</title>  <script type="module" src="${RELOAD_PATH}"></script>\n</head><body></body></html>`,
    );
    expect(withReload("<p>bare</p>")).toBe(
      `<script type="module" src="${RELOAD_PATH}"></script>\n<p>bare</p>`,
    );
  });
});

describe("the page server", () => {
  const made: string[] = [];
  const servers: PageServer[] = [];
  afterEach(async () => {
    for (const server of servers.splice(0)) await server.close();
    for (const dir of made.splice(0)) rmSync(dir, { recursive: true, force: true });
  });

  /** A page's folder and a mount beside it, served with `reload` or not; its base URL. */
  async function serving(reload: boolean) {
    const root = mkdtempSync(join(tmpdir(), "saya-serve-"));
    made.push(root);
    mkdirSync(join(root, "web", "pkg"), { recursive: true });
    mkdirSync(join(root, "run"));
    mkdirSync(join(root, "assets"));
    writeFileSync(join(root, "web", "index.html"), "<html><head></head><body>page</body></html>");
    writeFileSync(join(root, "assets", "ground.jpg"), Buffer.from([0xff, 0xd8, 0xff]));
    writeFileSync(join(root, "web", "pkg", "orbit_bg.wasm"), Buffer.from([0, 97, 115, 109]));
    writeFileSync(join(root, "run", "runner.js"), "export {};");
    const page = createPageServer({
      dir: join(root, "web"),
      mounts: { "/saya-run/": join(root, "run"), [ASSETS_MOUNT]: join(root, "assets") },
      reload,
    });
    servers.push(page);
    const port = await page.listen(0);
    return { page, base: `http://127.0.0.1:${port}` };
  }

  it("serves the page as it is on disk when not watching", async () => {
    const { base } = await serving(false);
    const index = await fetch(`${base}/`);
    expect(index.status).toBe(200);
    expect(await index.text()).toBe("<html><head></head><body>page</body></html>");
    const module = await fetch(`${base}/pkg/orbit_bg.wasm`);
    expect(module.headers.get("content-type")).toBe("application/wasm");
    expect((await fetch(`${base}/saya-run/runner.js`)).status).toBe(200);
    // The project's files, beside the page where it fetches them by name.
    const ground = await fetch(`${base}/assets/ground.jpg`);
    expect(ground.headers.get("content-type")).toBe("image/jpeg");
    expect([...new Uint8Array(await ground.arrayBuffer())]).toEqual([0xff, 0xd8, 0xff]);
    expect((await fetch(`${base}/assets/../web/index.html`)).status).not.toBe(200);
    expect((await fetch(`${base}/missing.js`)).status).toBe(404);
    expect((await fetch(`${base}${RELOAD_PATH}`)).status).toBe(404);
  });

  it("watching, adds the reload to pages and tells them of a rebuild and a failure", async () => {
    const { page, base } = await serving(true);
    expect(await (await fetch(`${base}/`)).text()).toContain(RELOAD_PATH);
    expect(await (await fetch(`${base}${RELOAD_PATH}`)).text()).toContain("EventSource");

    const stream = await fetch(`${base}${EVENTS_PATH}`);
    expect(stream.headers.get("content-type")).toBe("text/event-stream");
    const reader = stream.body!.getReader();
    const decoder = new TextDecoder();
    let heard = "";
    const until = async (text: string) => {
      while (!heard.includes(text)) heard += decoder.decode((await reader.read()).value);
    };
    await until(": saya");
    expect(page.listening).toBe(1);
    page.send("reload");
    await until("event: reload");
    page.send("failed", { message: "cargo build failed", output: "error[E0308]" });
    await until("error[E0308]");
    await reader.cancel();

    // A page that opens after a failure hears it at once.
    const late = await fetch(`${base}${EVENTS_PATH}`);
    const lateReader = late.body!.getReader();
    let lateHeard = "";
    while (!lateHeard.includes("event: failed")) {
      lateHeard += decoder.decode((await lateReader.read()).value);
    }
    await lateReader.cancel();
  });
});
