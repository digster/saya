// saya's page runner (`@saya/run`, saya-run/web/runner.js): how it times frames, with the
// browser's animation frames, document and window stood in for.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PAD_FLAT, insetsOf, padsFlat, run } from "../runner.js";

/** The animation frames asked for, each called with the stamp the test gives it. */
let frames: ((stamp: number) => void)[] = [];

/** Calls the next animation frame with `stampMs`, as the browser would at a display refresh. */
function nextFrame(stampMs: number): void {
  const frame = frames.shift();
  if (!frame) throw new Error("no frame was asked for");
  frame(stampMs);
}

/** An app that records what the runner tells it: its frames' times, its keys, its pads, and the
 * mouse's hold. */
function recordingApp() {
  const times: number[] = [];
  const keys: [string, string, boolean, number][] = [];
  const told: string[] = [];
  const pads: number[][] = [];
  let wantsLock = false;
  let wantsFullscreen = false;
  const app = {
    frame: (nowSec: number) => {
      times.push(nowSec);
      return false;
    },
    resize: () => {},
    insets: (top: number, right: number, bottom: number, left: number) => {
      told.push(`insets ${top} ${right} ${bottom} ${left}`);
    },
    pointer: () => {},
    wheel: () => {},
    magnify: () => {},
    key: (code: string, key: string, down: boolean, modifiers: number) => {
      keys.push([code, key, down, modifiers]);
      return code === "KeyW";
    },
    blur: () => told.push("blur"),
    pointerLock: () => wantsLock,
    locked: (locked: boolean) => told.push(`locked ${locked}`),
    motion: (dx: number, dy: number) => told.push(`motion ${dx} ${dy}`),
    fullscreen: () => wantsFullscreen,
    pads: (values: Float32Array) => pads.push(Array.from(values)),
    setActive: () => {},
    capture: () => Promise.resolve(new Uint8Array()),
    lost: () => false,
    restart: () => Promise.resolve(),
    restarts: () => 0,
  };
  return {
    app,
    times,
    keys,
    told,
    pads,
    wantLock: (wanted: boolean) => (wantsLock = wanted),
    wantFullscreen: (wanted: boolean) => (wantsFullscreen = wanted),
  };
}

/** The listeners the runner added, by target and event name: what a test fires. */
let listeners: Map<string, ((event: unknown) => void)[]>;
const listenOn = (target: string) => (name: string, listener: (event: unknown) => void) => {
  const key = `${target} ${name}`;
  listeners.set(key, [...(listeners.get(key) ?? []), listener]);
};
/** Fires `name` on `target` ("window", "document" or "canvas") with `event`. */
function fire(target: string, name: string, event: object = {}): void {
  for (const listener of listeners.get(`${target} ${name}`) ?? []) listener(event);
}
/** A key event as the DOM gives one. */
const keyboard = (code: string, key: string, more: object = {}) => ({
  code,
  key,
  shiftKey: false,
  ctrlKey: false,
  metaKey: false,
  altKey: false,
  repeat: false,
  target: {},
  preventDefault: () => {},
  ...more,
});

/** A mouse's pointer event as the DOM gives one. */
const mouse = (more: object = {}) => ({
  pointerId: 1,
  pointerType: "mouse",
  button: 0,
  clientX: 10,
  clientY: 10,
  shiftKey: false,
  ctrlKey: false,
  metaKey: false,
  altKey: false,
  ...more,
});

/** A gamepad of one button and one axis, in `mapping`'s layout. */
const pad = (index: number, mapping: string) => ({
  index,
  connected: true,
  mapping,
  buttons: [{ value: 0.5 }],
  axes: [1],
});

let pointerLockElement: unknown;
let lockRequests = 0;
let fullscreenRequests = 0;
let gamepads: unknown[] = [];

const canvas = {
  clientWidth: 320,
  clientHeight: 200,
  addEventListener: (name: string, listener: (event: unknown) => void) =>
    listenOn("canvas")(name, listener),
  getBoundingClientRect: () => ({ left: 0, top: 0, right: 320, bottom: 200 }),
  setPointerCapture: () => {},
  requestPointerLock: () => {
    lockRequests++;
    return Promise.resolve();
  },
} as unknown as HTMLCanvasElement;

beforeEach(() => {
  frames = [];
  listeners = new Map();
  pointerLockElement = null;
  lockRequests = 0;
  fullscreenRequests = 0;
  gamepads = [];
  vi.stubGlobal("requestAnimationFrame", (callback: (stamp: number) => void) => {
    frames.push(callback);
    return frames.length;
  });
  vi.stubGlobal("window", {
    devicePixelRatio: 2,
    innerWidth: 320,
    innerHeight: 200,
    addEventListener: listenOn("window"),
  });
  vi.stubGlobal("document", {
    addEventListener: listenOn("document"),
    visibilityState: "visible",
    get pointerLockElement() {
      return pointerLockElement;
    },
    fullscreenElement: null,
    documentElement: {
      requestFullscreen: () => {
        fullscreenRequests++;
        return Promise.resolve();
      },
    },
  });
  vi.stubGlobal("navigator", { getGamepads: () => gamepads });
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

  it("passes keys by their place, pressed and released, and releases them when the window blurs", async () => {
    // The additions plan, checkpoint 2: a game holds W to walk, so it must hear W come up.
    const { app, keys, told } = recordingApp();
    await run(() => Promise.resolve(app), canvas, {});
    let prevented = 0;
    const preventDefault = () => prevented++;
    fire("window", "keydown", keyboard("KeyW", "z", { preventDefault })); // an AZERTY keyboard
    fire("window", "keydown", keyboard("ShiftLeft", "Shift", { shiftKey: true }));
    fire("window", "keyup", keyboard("KeyW", "z", { preventDefault }));
    expect(keys).toEqual([
      ["KeyW", "z", true, 0],
      ["ShiftLeft", "Shift", true, 1],
      ["KeyW", "z", false, 0],
    ]);
    // The app used W, so the browser didn't have it; Shift it left alone.
    expect(prevented).toBe(2);
    fire("window", "blur");
    expect(told).toContain("blur");
  });

  it("leaves a key to a text field, and gives a page's own keys their presses first", async () => {
    const { app, keys } = recordingApp();
    await run(() => Promise.resolve(app), canvas, {
      onKey: (event) => event.code === "KeyH",
    });
    const field = { closest: (selector: string) => selector.includes("input") };
    fire("window", "keydown", keyboard("KeyW", "w", { target: field }));
    fire("window", "keydown", keyboard("KeyH", "h"));
    fire("window", "keyup", keyboard("KeyH", "h"));
    // The page took H's press; its release still reaches the app, whose runner drops a release
    // with no press (saya-run's HeldKeys).
    expect(keys).toEqual([["KeyH", "h", false, 0]]);
  });

  it("reads the standard pads before each frame, and passes none once after the last goes", async () => {
    const { app, pads } = recordingApp();
    await run(() => Promise.resolve(app), canvas, {});
    nextFrame(0);
    const southDown = {
      index: 1,
      connected: true,
      mapping: "standard",
      buttons: Array.from({ length: 17 }, (_, i) => ({ value: i === 0 ? 1 : 0 })),
      axes: [0.5, -0.25, 0, 0],
    };
    gamepads = [null, southDown, { ...southDown, index: 2, mapping: "" }];
    nextFrame(16);
    gamepads = [];
    nextFrame(32);
    nextFrame(48);
    expect(pads.length).toBe(2);
    expect(pads[0]!.length).toBe(PAD_FLAT);
    expect([pads[0]![0], pads[0]![1], pads[0]![18], pads[0]![19]]).toEqual([1, 1, 0.5, -0.25]);
    expect(pads[1]).toEqual([]);
  });

  it("takes the mouse's hold on a press while the app asks, and turns it by its motion", async () => {
    const { app, told, wantLock } = recordingApp();
    await run(() => Promise.resolve(app), canvas, {});
    fire("canvas", "pointerdown", mouse());
    expect(lockRequests).toBe(0);
    wantLock(true);
    fire("canvas", "pointerdown", mouse());
    expect(lockRequests).toBe(1);
    // A touch never asks for it.
    fire("canvas", "pointerdown", mouse({ pointerType: "touch" }));
    expect(lockRequests).toBe(1);
    pointerLockElement = canvas;
    fire("document", "pointerlockchange");
    fire("canvas", "pointermove", mouse({ movementX: 4, movementY: -2 }));
    pointerLockElement = null;
    fire("document", "pointerlockchange");
    expect(told).toEqual(["locked true", "motion 4 -2", "locked false"]);
  });

  it("asks for the whole screen on the next press after the app's answer changes", async () => {
    const { app, wantFullscreen } = recordingApp();
    await run(() => Promise.resolve(app), canvas, {});
    wantFullscreen(true);
    nextFrame(0);
    expect(fullscreenRequests).toBe(0);
    fire("window", "keydown", keyboard("KeyF", "f"));
    expect(fullscreenRequests).toBe(1);
    // Left by the browser's own key, the screen isn't asked for again while the answer stays.
    fire("window", "keydown", keyboard("KeyF", "f"));
    nextFrame(16);
    fire("window", "keydown", keyboard("KeyF", "f"));
    expect(fullscreenRequests).toBe(1);
  });
});

describe("the runner's readings", () => {
  it("flattens the standard pads and skips the rest", () => {
    const flat = padsFlat([pad(0, "standard"), null, pad(3, "xr-standard"), pad(4, "standard")]);
    expect(flat.length).toBe(2 * PAD_FLAT);
    expect([flat[0], flat[1], flat[2], flat[18]]).toEqual([0, 0.5, 0, 1]);
    expect(flat[PAD_FLAT]).toBe(4);
    expect(padsFlat(undefined).length).toBe(0);
  });

  it("works out the safe area over the canvas", () => {
    // A phone held upright, its notch 47 points down and its home bar 34 up, the canvas filling
    // the viewport: those are the canvas's own insets.
    const phone = { width: 390, height: 844 };
    const safe = { top: 47, right: 0, bottom: 34, left: 0 };
    expect(insetsOf({ top: 0, right: 390, bottom: 844, left: 0 }, safe, phone)).toEqual(safe);
    // A canvas below a 60-point header keeps none from the top, and half of the home bar's.
    const lower = { top: 60, right: 390, bottom: 827, left: 0 };
    expect(insetsOf(lower, safe, phone)).toEqual({ top: 0, right: 0, bottom: 17, left: 0 });
    expect(insetsOf({ top: NaN, right: 0, bottom: 0, left: 0 }, safe, phone).top).toBe(0);
  });
});
