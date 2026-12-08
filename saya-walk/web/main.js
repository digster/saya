// saya's walk in a page (the additions plan, checkpoint 2). saya's page runner (`@saya/run`) does
// what a browser does: the canvas's size and the safe area over it, the animation frames, the
// pointer's and the keys' events (pressed and released), the mouse held for looking, the whole
// screen, the gamepads, passed to the Rust module as numbers, and a lost device met by starting
// again. This file is the walk's own: the WebGPU fills, the failure panel and what the page
// reports. Everything drawn and steered is the walk's own Rust, as in the desktop window.
//
// `window.__SAYA__` tells a test where the page is: `ready` once a frame is drawn, the adapter,
// and with `?offscreen`, the captured frame's size, whether it was drawn as facets, the draws and
// triangles its leaves took, what its readout said, and where a point of the world falls on it; on
// the live page, where the walker is and which way they look, how many frames it has drawn, what
// the readout says, whether the mouse is held, and a way to lose the GPU's device and count the
// starts after.

import init, { WebWalk } from "./pkg/saya_walk.js";
// saya's page runner (`@saya/run`, saya-run/web/), which `saya serve` serves here.
import { run } from "./saya-run/runner.js";
// saya's WebGPU fill (`@saya/run/fill`), served beside the runner.
import { fillMissingWebGpu, fillUndefinedWebGpu, unreadProperty } from "./saya-run/fill.js";

const canvas = document.querySelector("#view");
const fatal = document.querySelector("#fatal");
/** `?offscreen`: one frame into a capture, shown on a 2D canvas. The rest of the query
 * (`?post=off`, `?at=x,z`, `?turn=degrees`, `?pitch=degrees`) is the walk's to read, in Rust
 * (`src/app.rs`). */
const offscreen = new URLSearchParams(location.search).has("offscreen");
/** The most device pixels a CSS pixel is drawn with, the fewest the budget lowers that to, and the
 * most pixels the drawing holds, as the walk's `MAX_PIXEL_RATIO`, `MIN_PIXEL_RATIO` and
 * `MAX_PIXELS` off iOS (`src/look.rs`): an offscreen capture is drawn at the size the walk would
 * draw the page. */
const MAX_PIXEL_RATIO = 2;
const MIN_PIXEL_RATIO = 1;
const MAX_PIXELS = 2e6;

/** Shows why the walk can't run, in place of the drawing. */
function fail(error) {
  // The page has no logger of its own: the console is where a browser test's sweep for errors
  // looks, and where a person opening the page would.
  // oxlint-disable-next-line no-console
  console.error(error);
  const message = String(error?.message ?? error);
  // When wgpu read a WebGPU property this browser leaves undefined, say which.
  const property = unreadProperty(error);
  const read = property ? ` (wgpu read ${property}, which this browser leaves undefined)` : "";
  fatal.textContent = `This page can't run here: ${message}${read}`;
  fatal.hidden = false;
  window.__SAYA__ = { ready: false, error: message, property, filled };
}

/** What the WebGPU fills filled in, for the page's report. */
let filled = [];

/** How many frames the live page has drawn, across its starts again. The walker steps once a
 * frame, by at most a quarter of a second (`frame` in `src/app.rs`), so a test holds a key over
 * frames, not the clock: a software GPU can hold one frame up for seconds. */
let frames = 0;

/** An offscreen capture's size in device pixels: the canvas's CSS size at the screen's scale,
 * capped, and lowered toward one pixel a point where it would hold more than the budget, as the
 * walk draws (`drawing_for` in `src/app.rs`). */
function captureSize({ width, height, scale }) {
  const full = Math.min(scale, MAX_PIXEL_RATIO);
  const drawn = width * full * height * full;
  const ratio =
    drawn <= MAX_PIXELS
      ? full
      : Math.max(full * Math.sqrt(MAX_PIXELS / drawn), Math.min(MIN_PIXEL_RATIO, full));
  return {
    width: Math.max(1, Math.round(width * ratio)),
    height: Math.max(1, Math.round(height * ratio)),
  };
}

/** Draws the captured frame onto the canvas with a 2D context: the offscreen page's picture. */
function showCapture(walk, rgba, { width, height }) {
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d");
  context.putImageData(new ImageData(new Uint8ClampedArray(rgba), width, height), 0, 0);
  window.__SAYA__ = {
    ready: true,
    offscreen: true,
    adapter: walk.adapter(),
    width,
    height,
    filled,
    facets: walk.facets(),
    leavesDrawn: Array.from(walk.leavesDrawn()),
    readout: walk.readout(),
    // Where the world's point falls on the captured frame, in pixels from its top left.
    pixelOf: (x, y, z) => Array.from(walk.pixelOf(x, y, z, width, height)),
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
  const running = await run(WebWalk, canvas, {
    query: location.search,
    offscreen,
    captureSize,
    onCapture: showCapture,
    onError: fail,
    onFrame: (walk, first) => {
      frames++;
      if (!first) return;
      window.__SAYA__ = {
        ready: true,
        offscreen: false,
        adapter: walk.adapter(),
        filled,
        // Where the walker's eye is and which way they look ([x, y, z, yaw, pitch]), or null
        // while the walk starts again after a lost device.
        walker: () => {
          const walker = Array.from(running.app().walker());
          return walker.length === 5 ? walker : null;
        },
        frames: () => frames,
        mouseHeld: () => running.app().mouseHeld(),
        readout: () => running.app().readout(),
        lose: () => running.app().lose(),
        restarts: () => running.restarts(),
      };
    },
  });
}

// Until the page is ready, an error thrown where no promise of ours can catch it shows why. The
// walk's start is Rust's async code, run from the browser's own callbacks: a browser API
// failing in there surfaces only as an uncaught error, and `start()` never settles.
function failToStart(event) {
  if (window.__SAYA__?.ready) return;
  fail("reason" in event ? event.reason : (event.error ?? new Error(event.message)));
}
window.addEventListener("error", failToStart);
window.addEventListener("unhandledrejection", failToStart);

start().catch(fail);
