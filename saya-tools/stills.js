// @saya/tools/stills: a saya project's stills (graphics library plan, checkpoint 6; it was the
// lab's `tests/playwright.config.ts` and the example's `tests/example.config.ts` and stills).
//
// A still is a page's frame, compared pixel for pixel with the picture recorded before. It's
// drawn on WebGPU on SwiftShader, Chromium's software GPU, asked for by flag, so it comes out the
// same on any machine (a real GPU's rounding differs) and on a machine with no GPU at all. A test
// checks that's what it got: a browser that ignored the flags would draw on the real GPU and
// differ only on another machine. The page draws offscreen, into a capture, since a headless
// browser's software WebGPU loses its device once a canvas frame is shown.
//
// For Playwright, which a project installs itself (an optional peer): a project of stills, a
// page served for them, and what a still's test does. Nothing here imports Playwright.

import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import pngjs from "pngjs";

/**
 * What a still's browser is launched with on `platform`: WebGPU, and every GPU path on SwiftShader.
 *
 * On Linux the compositor runs on SwiftShader's Vulkan too (`--use-vulkan=swiftshader`, ANGLE on
 * Vulkan), so a live page's WebGPU canvas can be shown. On ANGLE's GL SwiftShader, Chrome treats
 * the GPU as software, composites in software, finds no shared image to back a WebGPU canvas's
 * swap chain ("Could not find SharedImageBackingFactory … WebgpuSwapChainTexture"), and destroys
 * the device at its first frame shown: a live page was lost about once a second, and none of its
 * work finished first (sandcastle-sim's wish 11). On the Vulkan compositor a live page kept its
 * device a minute through, 60 frames a second, every frame's work done and every read-back
 * mapped. Elsewhere (a Mac's Chrome composites with Metal) the flags are as they were.
 */
export function softwareGpuArgs(platform = process.platform) {
  const base = [
    "--enable-unsafe-webgpu",
    "--use-webgpu-adapter=swiftshader",
    "--enable-unsafe-swiftshader",
    "--ignore-gpu-blocklist",
  ];
  return platform === "linux"
    ? [...base, "--use-angle=vulkan", "--use-vulkan=swiftshader", "--enable-features=Vulkan"]
    : [...base, "--use-angle=swiftshader"];
}

/** This platform's {@link softwareGpuArgs}. */
export const SOFTWARE_GPU_ARGS = Object.freeze(softwareGpuArgs());

/** What the adapter calls itself on SwiftShader. */
export const SOFTWARE_GPU = "swiftshader";

/** Where pictures are kept: by platform, since a still on SwiftShader matches on any one OS. */
export const SNAPSHOT_PATHS = "{testDir}/screenshots/{platform}/{arg}{ext}";

/** A few stray pixels (a sub-pixel edge) may differ; a changed look moves thousands. */
export const STILL_MATCH = Object.freeze({ threshold: 0.1, maxDiffPixelRatio: 0.002 });

/** The environment variable that holds every still to every pixel ({@link expectStill}). */
export const EXACT_STILLS = "SAYA_STILLS_EXACT";

/** Whether `env` asks for exact stills: `SAYA_STILLS_EXACT` set to anything but "", "0" or "false". */
export function exactStills(env = process.env) {
  const value = env[EXACT_STILLS];
  return value !== undefined && !["", "0", "false"].includes(value.trim().toLowerCase());
}

/**
 * How two RGBA pictures of one size differ: how many pixels aren't the same to the byte, and the
 * first of them (x, y), or null. A picture of another size differs everywhere.
 */
export function differingPixels(actual, expected) {
  if (actual.width !== expected.width || actual.height !== expected.height) {
    return {
      count: Math.max(actual.width * actual.height, expected.width * expected.height),
      first: null,
    };
  }
  let count = 0;
  let first = null;
  for (let i = 0; i < actual.data.length; i += 4) {
    if (
      actual.data[i] !== expected.data[i] ||
      actual.data[i + 1] !== expected.data[i + 1] ||
      actual.data[i + 2] !== expected.data[i + 2] ||
      actual.data[i + 3] !== expected.data[i + 3]
    ) {
      count++;
      if (first === null) {
        const pixel = i / 4;
        first = { x: pixel % actual.width, y: Math.floor(pixel / actual.width) };
      }
    }
  }
  return { count, first };
}

/**
 * Whether {@link expectStill} compares every pixel itself: when `env` asks for exact stills, the
 * still is `recorded`, and Playwright isn't recording stills that changed (`updateSnapshots` "all"
 * or "changed"; its default, "missing", records only those not there yet).
 */
export function comparesExactly({ env = process.env, recorded, updateSnapshots }) {
  return exactStills(env) && recorded && !["all", "changed"].includes(updateSnapshots);
}

/**
 * Compares `picture` (a PNG, as {@link png} makes it) with the still recorded as `name`, inside a
 * Playwright test. Normally by the project's `toMatchSnapshot` options ({@link STILL_MATCH}: a few
 * stray pixels may differ). With `SAYA_STILLS_EXACT=1`, every pixel must be the same to the byte,
 * for a change meant to draw nothing (soccer-sim's wish): Playwright's own comparison skips pixels
 * it judges anti-aliased even with no tolerance, so this one compares the pixels itself, and
 * writes what was drawn beside the test's results when they differ. A still not yet recorded, or
 * one being recorded (`--update-snapshots`), goes through `toMatchSnapshot` either way.
 */
export async function expectStill(picture, name, env = process.env) {
  const { expect, test } = await import("@playwright/test");
  const info = test.info();
  const path = info.snapshotPath(name);
  const how = { env, recorded: existsSync(path), updateSnapshots: info.config.updateSnapshots };
  if (!comparesExactly(how)) {
    expect(picture).toMatchSnapshot(name);
    return;
  }
  const { count, first } = differingPixels(
    pngjs.PNG.sync.read(picture),
    pngjs.PNG.sync.read(readFileSync(path)),
  );
  if (count === 0) return;
  const drawn = info.outputPath(name.replace(/\.png$/, "-actual.png"));
  writeFileSync(drawn, picture);
  const where = first ? `, the first at (${first.x}, ${first.y})` : " (another size)";
  throw new Error(
    `${name}: ${count} pixels differ from ${path}${where}; ${EXACT_STILLS} holds every pixel. ` +
      `What was drawn is at ${drawn}.`,
  );
}

/**
 * Playwright's `use` for a browser on the software GPU: full Chromium (the headless shell has no
 * WebGPU), the one at `executablePath` if given (a machine with its own build), else Playwright's.
 */
export function softwareGpu({ executablePath = process.env["PLAYWRIGHT_CHROMIUM_PATH"] } = {}) {
  return {
    ...(executablePath ? {} : { channel: "chromium" }),
    launchOptions: {
      args: [...SOFTWARE_GPU_ARGS],
      ...(executablePath ? { executablePath } : {}),
    },
  };
}

/**
 * A Playwright project of stills: `testDir`'s `testMatch`, each drawn at `viewport` one device
 * pixel to a CSS pixel on the software GPU, against `baseURL`, compared by {@link STILL_MATCH}.
 * `use` is laid under it (a device's settings). `workers` draw at once; each has `timeout`.
 */
export function stillsProject({
  name = "stills",
  testDir,
  testMatch,
  viewport,
  baseURL,
  use = {},
  workers,
  timeout,
  expectTimeout,
}) {
  return {
    name,
    testDir,
    ...(testMatch ? { testMatch } : {}),
    fullyParallel: true,
    ...(workers ? { workers } : {}),
    ...(timeout ? { timeout } : {}),
    expect: {
      ...(expectTimeout ? { timeout: expectTimeout } : {}),
      toMatchSnapshot: { ...STILL_MATCH },
    },
    snapshotPathTemplate: SNAPSHOT_PATHS,
    use: { ...use, ...softwareGpu(), viewport, deviceScaleFactor: 1, baseURL },
  };
}

/** The `saya` command, beside this file. */
export const SAYA_BIN = join(dirname(fileURLToPath(import.meta.url)), "bin", "saya.js");

/**
 * Playwright's `webServer` for a project's page: `saya serve` on `port`, without watching (the
 * page exactly as on disk), the module built first (minutes the first time, hence the timeout).
 */
export function pageServer({ dir, port, release = false }) {
  return {
    command: `node "${SAYA_BIN}" serve "${dir}" --port ${port} --no-watch${release ? " --release" : ""}`,
    url: `http://127.0.0.1:${port}/`,
    reuseExistingServer: false,
    timeout: 600_000,
    stdout: "pipe",
  };
}

/** What the page's WebGPU adapter calls itself ("" with none). */
export function adapterArchitecture(page) {
  return page.evaluate(async () => (await navigator.gpu.requestAdapter())?.info.architecture ?? "");
}

/** Throws unless the page draws on the software GPU, as a still must. */
export async function assertSoftwareGpu(page) {
  const architecture = await adapterArchitecture(page);
  if (architecture !== SOFTWARE_GPU) {
    throw new Error(
      `a still must be drawn on WebGPU on SwiftShader, but the adapter is "${architecture}": ` +
        "was the browser launched with softwareGpu()?",
    );
  }
}

/** The pixels on the page's 2D canvas (`selector`), as RGBA bytes: an offscreen page's capture. */
export function canvasRgba(page, selector = "canvas") {
  return page.evaluate((query) => {
    const canvas = document.querySelector(query);
    if (!(canvas instanceof HTMLCanvasElement)) throw new Error(`no canvas at ${query}`);
    const { data } = canvas.getContext("2d").getImageData(0, 0, canvas.width, canvas.height);
    return Array.from(data);
  }, selector);
}

/**
 * `rgba` (width × height × 4 bytes) as a PNG. With `alpha` false it's written as RGB, which pngjs
 * does by laying each pixel over white by its alpha: for a capture whose alpha isn't coverage (as
 * Rubirium's glow mask), and how Rubirium's stills have always been recorded.
 */
export function png(rgba, width, height, { alpha = true } = {}) {
  if (rgba.length !== width * height * 4) {
    throw new Error(`${rgba.length} bytes aren't a ${width} × ${height} RGBA picture`);
  }
  const picture = new pngjs.PNG({ width, height });
  picture.data = Buffer.from(rgba);
  return alpha ? pngjs.PNG.sync.write(picture) : pngjs.PNG.sync.write(picture, { colorType: 2 });
}
