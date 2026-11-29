// saya's page runner (`@saya/run`, saya-run/web/runner.js): how it times frames, with the
// browser's animation frames, document and window stood in for.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { run } from "../runner.js";

/** The animation frames asked for, each called with the stamp the test gives it. */
let frames: ((stamp: number) => void)[] = [];

/** Calls the next animation frame with `stampMs`, as the browser would at a display refresh. */
function nextFrame(stampMs: number): void {
  const frame = frames.shift();
  if (!frame) throw new Error("no frame was asked for");
  frame(stampMs);
}

/** An app that records the times its frames are given. */
function recordingApp() {
  const times: number[] = [];
  const app = {
    frame: (nowSec: number) => {
      times.push(nowSec);
      return false;
    },
    resize: () => {},
    pointer: () => {},
    wheel: () => {},
    magnify: () => {},
    key: () => false,
    setActive: () => {},
    capture: () => Promise.resolve(new Uint8Array()),
    lost: () => false,
    restart: () => Promise.resolve(),
    restarts: () => 0,
  };
  return { app, times };
}

const canvas = {
  clientWidth: 320,
  clientHeight: 200,
  addEventListener: () => {},
  getBoundingClientRect: () => ({ left: 0, top: 0 }),
  setPointerCapture: () => {},
} as unknown as HTMLCanvasElement;

beforeEach(() => {
  frames = [];
  vi.stubGlobal("requestAnimationFrame", (callback: (stamp: number) => void) => {
    frames.push(callback);
    return frames.length;
  });
  vi.stubGlobal("window", { devicePixelRatio: 2, addEventListener: () => {} });
  vi.stubGlobal("document", { addEventListener: () => {}, visibilityState: "visible" });
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
    },
  );
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("saya's page runner", () => {
  it("times each frame by its animation frame's stamp, as steady as the display", async () => {
    // Graphics library plan, checkpoint 4: the lab's bench read the frames' intervals from when
    // the callback ran, which a GPU-bound frame stretches unevenly (54 fps where the display
    // gave 60); the animation frame's own stamp is the refresh it belongs to.
    const { app, times } = recordingApp();
    await run(() => Promise.resolve(app), canvas, {});
    nextFrame(1000);
    nextFrame(1016.5);
    nextFrame(1050);
    expect(times).toEqual([1, 1.0165, 1.05]);
  });

  it("gives a page's own clock to the frames when it passes one", async () => {
    const { app, times } = recordingApp();
    let now = 7;
    await run(() => Promise.resolve(app), canvas, { clock: () => now });
    nextFrame(1000);
    now = 8;
    nextFrame(2000);
    expect(times).toEqual([7, 8]);
  });
});
