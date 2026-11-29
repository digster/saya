// saya's example in a page (graphics library plan, checkpoints 1 and 3). saya's page runner
// (`@saya/run`) does what a browser does: the canvas's size, the animation frames, the pointer's,
// the wheel's and the keys' events, passed to the Rust module as numbers, and a lost device met by
// starting again. This file is the example's own: the WebGPU fills, the failure panel and what the
// page reports. Everything drawn is the example's own Rust, as in the desktop window.
//
// `window.__SAYA__` tells a test where the page is: `ready` once a frame is drawn, the adapter,
// and with `?offscreen`, the captured frame's size; on the live page, where the camera is, and a
// way to lose the GPU's device and count the starts after.

import init, { WebExample } from "./pkg/saya_example.js";
// saya's page runner (`@saya/run`, saya-run/web/), which the example's server serves here.
import { run } from "./saya-run/runner.js";
// saya's WebGPU fill (`@saya/run/fill`), served beside the runner.
import { fillMissingWebGpu, fillUndefinedWebGpu, unreadProperty } from "./saya-run/fill.js";

const canvas = document.querySelector("#view");
const fatal = document.querySelector("#fatal");
/** `?offscreen`: one frame into a capture, shown on a 2D canvas. The rest of the query
 * (`?post=off`, `?view=x,y,z`) is the example's to read, in Rust (`src/app.rs`). */
const offscreen = new URLSearchParams(location.search).has("offscreen");
/** The most device pixels a CSS pixel is drawn with, as the example's `MAX_PIXEL_RATIO`: an
 * offscreen capture is drawn at this size. */
const MAX_PIXEL_RATIO = 2;

/** Shows why the example can't run, in place of the drawing. */
function fail(error) {
  // The page has no logger of its own: the console is where a browser test's sweep for errors
  // looks, and where a person opening the page would.
  // oxlint-disable-next-line no-console
  console.error(error);
  const message = String(error?.message ?? error);
  // When wgpu read a WebGPU property this browser leaves undefined, say which.
  const property = unreadProperty(error);
  const read = property ? ` (wgpu read ${property}, which this browser leaves undefined)` : "";
  fatal.textContent = `The example can't run here: ${message}${read}`;
  fatal.hidden = false;
  window.__SAYA__ = { ready: false, error: message, property, filled };
}

/** What the WebGPU fills filled in, for the page's report. */
let filled = [];

/** An offscreen capture's size in device pixels: the canvas's CSS size at the screen's scale,
 * capped, as the example draws. */
function captureSize({ width, height, scale }) {
  const ratio = Math.min(scale, MAX_PIXEL_RATIO);
  return {
    width: Math.max(1, Math.round(width * ratio)),
    height: Math.max(1, Math.round(height * ratio)),
  };
}

/** Draws the captured frame onto the canvas with a 2D context: the offscreen page's picture. */
function showCapture(example, rgba, { width, height }) {
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d");
  context.putImageData(new ImageData(new Uint8ClampedArray(rgba), width, height), 0, 0);
  window.__SAYA__ = {
    ready: true,
    offscreen: true,
    adapter: example.adapter(),
    width,
    height,
    filled,
  };
}

async function start() {
  if (!("gpu" in navigator)) {
    throw new Error("this browser has no WebGPU");
  }
  // Before wgpu first reads the browser's WebGPU: what a browser like Safari lacks, filled in,
  // and then what a real adapter declares but leaves undefined.
  const missing = fillMissingWebGpu();
  const empty = fillUndefinedWebGpu(await navigator.gpu.requestAdapter());
  filled = [...missing.limits, ...missing.adapterInfo, ...empty.limits, ...empty.adapterInfo];
  await init();
  const running = await run(WebExample, canvas, {
    query: location.search,
    offscreen,
    captureSize,
    onCapture: showCapture,
    onError: fail,
    onFrame: (example, first) => {
      if (!first) return;
      window.__SAYA__ = {
        ready: true,
        offscreen: false,
        adapter: example.adapter(),
        filled,
        // Where the camera is, or null while the example starts again after a lost device.
        eye: () => {
          const eye = Array.from(running.app().eye());
          return eye.length === 3 ? eye : null;
        },
        lose: () => running.app().lose(),
        restarts: () => running.restarts(),
      };
    },
  });
}

// Until the page is ready, an error thrown where no promise of ours can catch it shows why. The
// example's start is Rust's async code, run from the browser's own callbacks: a browser API
// failing in there surfaces only as an uncaught error, and `start()` never settles.
function failToStart(event) {
  if (window.__SAYA__?.ready) return;
  fail("reason" in event ? event.reason : (event.error ?? new Error(event.message)));
}
window.addEventListener("error", failToStart);
window.addEventListener("unhandledrejection", failToStart);

start().catch(fail);
