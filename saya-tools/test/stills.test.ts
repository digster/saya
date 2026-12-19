// @saya/tools/stills: the browser a still is drawn in, the project of stills, the page's server,
// and a still's picture.

import { join } from "node:path";
import pngjs from "pngjs";
import { describe, expect, it } from "vitest";
import {
  comparesExactly,
  differingPixels,
  exactStills,
  pageServer,
  png,
  SAYA_BIN,
  SNAPSHOT_PATHS,
  SOFTWARE_GPU_ARGS,
  softwareGpu,
  softwareGpuArgs,
  STILL_MATCH,
  stillsProject,
} from "../stills.js";

describe("a still's browser", () => {
  it("composites on Vulkan SwiftShader on Linux, so a live page keeps its device", () => {
    const linux = softwareGpuArgs("linux");
    expect(linux).toContain("--use-webgpu-adapter=swiftshader");
    expect(linux).toEqual(
      expect.arrayContaining([
        "--use-vulkan=swiftshader",
        "--use-angle=vulkan",
        "--enable-features=Vulkan",
      ]),
    );
    expect(linux).not.toContain("--use-angle=swiftshader");
    const mac = softwareGpuArgs("darwin");
    expect(mac).toContain("--use-angle=swiftshader");
    expect(mac.some((flag) => flag.includes("vulkan"))).toBe(false);
    expect(SOFTWARE_GPU_ARGS).toEqual(softwareGpuArgs(process.platform));
  });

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

/** A 2 × 2 picture of `bytes`. */
const picture = (bytes: number[]) => ({ width: 2, height: 2, data: bytes });

describe("an exact still", () => {
  it("is asked for by SAYA_STILLS_EXACT, set to anything but nothing, 0 or false", () => {
    expect(exactStills({})).toBe(false);
    for (const value of ["", "0", "false", " FALSE "]) {
      expect(exactStills({ SAYA_STILLS_EXACT: value })).toBe(false);
    }
    for (const value of ["1", "true", "yes"]) {
      expect(exactStills({ SAYA_STILLS_EXACT: value })).toBe(true);
    }
  });

  it("is compared exactly when asked, recorded, and not being recorded again", () => {
    const exact = { SAYA_STILLS_EXACT: "1" };
    // Playwright's default records only stills not there yet: the rest are compared.
    expect(comparesExactly({ env: exact, recorded: true, updateSnapshots: "missing" })).toBe(true);
    expect(comparesExactly({ env: exact, recorded: true, updateSnapshots: "none" })).toBe(true);
    expect(comparesExactly({ env: exact, recorded: true, updateSnapshots: "changed" })).toBe(false);
    expect(comparesExactly({ env: exact, recorded: true, updateSnapshots: "all" })).toBe(false);
    expect(comparesExactly({ env: exact, recorded: false, updateSnapshots: "missing" })).toBe(
      false,
    );
    expect(comparesExactly({ env: {}, recorded: true, updateSnapshots: "missing" })).toBe(false);
  });

  it("differs by every pixel not the same to the byte, the first named", () => {
    const black = [0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255];
    expect(differingPixels(picture(black), picture(black))).toEqual({ count: 0, first: null });
    // One level off in one channel, at (1, 1), and the alpha at (0, 1): a tolerant comparison
    // passes both.
    const off = [...black];
    off[14] = 1;
    off[11] = 254;
    expect(differingPixels(picture(off), picture(black))).toEqual({
      count: 2,
      first: { x: 0, y: 1 },
    });
    expect(
      differingPixels({ width: 1, height: 4, data: black }, picture(black)).count,
    ).toBeGreaterThan(0);
  });
});
