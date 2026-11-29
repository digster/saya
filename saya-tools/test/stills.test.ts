// @saya/tools/stills: the browser a still is drawn in, the project of stills, the page's server,
// and a still's picture.

import { join } from "node:path";
import pngjs from "pngjs";
import { describe, expect, it } from "vitest";
import {
  pageServer,
  png,
  SAYA_BIN,
  SNAPSHOT_PATHS,
  SOFTWARE_GPU_ARGS,
  softwareGpu,
  STILL_MATCH,
  stillsProject,
} from "../stills.js";

describe("a still's browser", () => {
  it("draws WebGPU on SwiftShader, in Playwright's Chromium or the one named", () => {
    // The machine's own PLAYWRIGHT_CHROMIUM_PATH is the default, so it's set here, not inherited:
    // a run that set it for the browser suite failed this test.
    const machine = process.env["PLAYWRIGHT_CHROMIUM_PATH"];
    try {
      delete process.env["PLAYWRIGHT_CHROMIUM_PATH"];
      expect(SOFTWARE_GPU_ARGS).toContain("--use-webgpu-adapter=swiftshader");
      expect(softwareGpu()).toEqual({
        channel: "chromium",
        launchOptions: { args: [...SOFTWARE_GPU_ARGS] },
      });
      expect(softwareGpu({ executablePath: "/opt/chrome" })).toEqual({
        launchOptions: { args: [...SOFTWARE_GPU_ARGS], executablePath: "/opt/chrome" },
      });
      process.env["PLAYWRIGHT_CHROMIUM_PATH"] = "/opt/named";
      expect(softwareGpu()).toEqual({
        launchOptions: { args: [...SOFTWARE_GPU_ARGS], executablePath: "/opt/named" },
      });
    } finally {
      if (machine === undefined) delete process.env["PLAYWRIGHT_CHROMIUM_PATH"];
      else process.env["PLAYWRIGHT_CHROMIUM_PATH"] = machine;
    }
  });

  it("is a project's, each still at its viewport one pixel to a pixel, compared as stills are", () => {
    const project = stillsProject({
      testDir: "./stills",
      viewport: { width: 960, height: 600 },
      baseURL: "http://127.0.0.1:5181",
      use: { locale: "en-GB" },
      workers: 3,
    });
    expect(project).toMatchObject({
      name: "stills",
      testDir: "./stills",
      fullyParallel: true,
      workers: 3,
      snapshotPathTemplate: SNAPSHOT_PATHS,
      expect: { toMatchSnapshot: STILL_MATCH },
      use: {
        locale: "en-GB",
        viewport: { width: 960, height: 600 },
        deviceScaleFactor: 1,
        baseURL: "http://127.0.0.1:5181",
      },
    });
    expect((project.use as { launchOptions: { args: string[] } }).launchOptions.args).toEqual([
      ...SOFTWARE_GPU_ARGS,
    ]);
  });

  it("is served the page as it is, by saya serve without watching", () => {
    const server = pageServer({ dir: ".", port: 5181 });
    expect(server.command).toBe(`node "${SAYA_BIN}" serve "." --port 5181 --no-watch`);
    expect(server.url).toBe("http://127.0.0.1:5181/");
    expect(SAYA_BIN).toBe(join(import.meta.dirname, "..", "bin", "saya.js"));
    expect(pageServer({ dir: "x", port: 1, release: true }).command).toMatch(/--release$/);
  });
});

describe("a still's picture", () => {
  it("is the capture's pixels as a PNG, its alpha kept, or laid over white as RGB", () => {
    const rgba = [255, 0, 0, 255, 0, 255, 0, 128];
    const withAlpha = pngjs.PNG.sync.read(png(rgba, 2, 1));
    expect(Array.from(withAlpha.data)).toEqual(rgba);
    const rgb = pngjs.PNG.sync.read(png(rgba, 2, 1, { alpha: false }));
    expect(Array.from(rgb.data)).toEqual([255, 0, 0, 255, 127, 255, 127, 255]);
    expect(() => png([1, 2, 3], 1, 1)).toThrow(/aren't a 1 × 1 RGBA picture/);
  });
});
