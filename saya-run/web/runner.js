// saya's page runner, its script half (graphics library plan, checkpoints 3 and 4; L8). The
// module's half is saya-run's `web_app!`, which makes the class this drives: `start`, `frame`,
// `resize`, `pointer`, `wheel`, `magnify`, `key`, `setActive`, `capture`, `lost` and `restart`.
// This file is what a browser does and the app doesn't: the canvas's size, the DOM's events turned
// into those calls, the animation frames, the page hidden and shown, and a lost GPU device met by
// starting again, what came meanwhile kept for the new app.
//
// It knows nothing of the app it runs. Two pages use it, saya's example and Rubirium's lab (the
// `@saya/run` package, from checkpoint 4); checkpoint 6 publishes it with saya's other packages.
// The lab's page adds what it needs through hooks: its own keys before the app's, its panels
// before and after each frame, and its own clock.
//
// Sizes and positions go to the app in CSS pixels (points), with the screen's scale beside them;
// the app works out how many pixels it draws, and wgpu sizes the canvas to match.

/** What's held with a key or a pointer, as the app reads it: 1 Shift, 2 Ctrl or Meta, 4 Alt,
 * 8 the key repeating. */
export function modifierBits(event) {
  return (
    (event.shiftKey ? 1 : 0) |
    (event.ctrlKey || event.metaKey ? 2 : 0) |
    (event.altKey ? 4 : 0) |
    (event.repeat ? 8 : 0)
  );
}

/** How many times a start after a lost device is tried, and the wait before the second try,
 * doubled before each after it (0.2 + 0.4 + 0.8 + 1.6 s: about three seconds in all). */
export const RESTART_TRIES = 5;
export const RESTART_WAIT_MS = 200;

/** The most events kept for a new app while it starts: a few seconds of a pointer's moves. */
export const MOST_QUEUED = 512;

/** Seconds on the page's own clock, which frames and pointers share unless a page passes its own. */
export const pageClock = () => performance.now() / 1000;

/** The pointer's phases, as the app numbers them. */
export const PHASE = { down: 0, move: 1, up: 2, cancel: 3 };

/** The view: the canvas's size in CSS pixels, and the screen's device pixels for each. */
export function viewOf(canvas) {
  return {
    width: canvas.clientWidth,
    height: canvas.clientHeight,
    scale: window.devicePixelRatio || 1,
  };
}

/**
 * Whether a key belongs to what's focused rather than to the app: typing in a text field, or
 * Space and Enter pressing a focused button. Neither the page's keys nor the app's take those.
 */
export function keyForFocus(event) {
  const target = event.target;
  if (typeof target?.closest !== "function") return false;
  if (target.closest("input, textarea, select, [contenteditable='true']")) return true;
  return Boolean(target.closest("button")) && (event.key === " " || event.key === "Enter");
}

/**
 * Starts an app on `canvas` and runs it.
 *
 * `start` is a class `web_app!` made, started from the page's query string, or a function
 * `(canvas, view, offscreen)` that starts one (a class made with `own start`, from what its page
 * made: Rubirium's lab starts its session over the world the page made first).
 *
 * - `query`: the page's query string, for a class that reads its setup from it.
 * - `offscreen`: no surface on the canvas (a headless browser's software WebGPU loses its device
 *   once a frame is shown on one). With `onCapture`, one frame is drawn into a capture of
 *   `captureSize(view)` pixels and handed to it, and nothing runs after; without, the frames run
 *   as ever and draw nothing (the app is captured on demand).
 * - `clock()`: seconds, the time frames and pointers are given. By default a frame is given its
 *   animation frame's stamp (when the display's refresh it belongs to began, as a phone's display
 *   link gives it), so its intervals are as steady as the display; pointers are given the page's
 *   clock (`pageClock`), on the same timebase.
 * - `beforeFrame(app, nowSec)`: before each frame (a page's camera or touches for it).
 * - `onFrame(app, first, nowSec)`: after each frame; `first` on the first on screen (a page's
 *   panels).
 * - `onKey(event)`: a key, before the app has it; true when the page took it, and the app
 *   doesn't see it. Keys for a text field or a focused button reach neither.
 * - `onError(error)`: why it stopped.
 *
 * Returns a handle whose `app()` is the app (the same object throughout: a lost device starts it
 * again in place), and whose `restarts()` counts the times it was started again.
 */
export async function run(start, canvas, options) {
  const {
    query = "",
    offscreen = false,
    captureSize,
    onCapture,
    clock,
    beforeFrame,
    onFrame,
    onKey,
    onError,
  } = options;
  const view = viewOf(canvas);
  const app =
    typeof start.start === "function"
      ? await start.start(canvas, view.width, view.height, view.scale, offscreen, query)
      : await start(canvas, view, offscreen);
  if (offscreen && onCapture) {
    const { width, height } = captureSize(viewOf(canvas));
    onCapture(app, await app.capture(width, height), { width, height });
    return { app: () => app, restarts: () => 0 };
  }

  let stopped = false;
  let restarting = false;
  const stop = (error) => {
    stopped = true;
    onError?.(error);
  };

  /** Events that came while the app was being started again, for it once it runs, in order. */
  const queued = [];
  /** Gives `call` the app, or keeps it for when it runs again while it starts. Returns what the
   * call did, or false for a call kept. */
  const deliver = (call) => {
    if (stopped) return false;
    if (restarting) {
      if (queued.length < MOST_QUEUED) queued.push(call);
      return false;
    }
    return call(app);
  };

  /** A lost device: the app started again on a new device on the same canvas, carrying over
   * what it can (its `restart()`), and what came meanwhile handed to it. Just after a loss the
   * browser can have no adapter to give (Chrome's software GPU had none for a moment), so a
   * restart that fails is tried again, a little later each time, before the runner gives up. */
  async function restart() {
    restarting = true;
    for (let attempt = 1; ; attempt++) {
      try {
        await app.restart();
        break;
      } catch (error) {
        if (attempt >= RESTART_TRIES) {
          stop(error);
          break;
        }
        await new Promise((resolve) => setTimeout(resolve, RESTART_WAIT_MS * 2 ** (attempt - 1)));
      }
    }
    restarting = false;
    for (const call of queued.splice(0)) deliver(call);
  }

  /** Seconds for a pointer event: the page's clock, or its own. */
  const pointerClock = clock ?? pageClock;
  const loop = (stampMs) => {
    if (stopped) return;
    if (!restarting) {
      if (app.lost()) {
        void restart();
      } else {
        try {
          // The animation frame's own stamp, not when this callback ran: a frame the GPU holds up
          // starts late, and timing it by the callback would read a 60 fps display as 54
          // (graphics library plan, checkpoint 4: the lab's bench).
          const now = clock ? clock() : stampMs / 1000;
          beforeFrame?.(app, now);
          const first = app.frame(now);
          onFrame?.(app, first, now);
        } catch (error) {
          stop(error);
          return;
        }
      }
    }
    requestAnimationFrame(loop);
  };
  requestAnimationFrame(loop);

  const at = (event) => {
    const box = canvas.getBoundingClientRect();
    return [event.clientX - box.left, event.clientY - box.top];
  };
  // What a pointer event says is read when it happens, so one kept for a new app is replayed as
  // it was.
  const pointer = (phase) => (event) => {
    if (phase === PHASE.down) canvas.setPointerCapture(event.pointerId);
    const args = [
      phase,
      event.pointerId,
      event.pointerType,
      event.button,
      ...at(event),
      pointerClock(),
      modifierBits(event),
    ];
    deliver((running) => running.pointer(...args));
  };
  canvas.addEventListener("pointerdown", pointer(PHASE.down));
  canvas.addEventListener("pointermove", pointer(PHASE.move));
  canvas.addEventListener("pointerup", pointer(PHASE.up));
  canvas.addEventListener("pointercancel", pointer(PHASE.cancel));

  // A trackpad's pinch: Safari sends its own gesture events, with the scale since the pinch
  // began; other browsers send a wheel with Ctrl held. While Safari's gesture runs, a wheel with
  // Ctrl is the same pinch, so it's left alone.
  let gesture;
  canvas.addEventListener("gesturestart", (event) => {
    event.preventDefault();
    gesture = 1;
  });
  canvas.addEventListener("gesturechange", (event) => {
    event.preventDefault();
    if (gesture === undefined || !(event.scale > 0)) return;
    const delta = event.scale / gesture - 1;
    gesture = event.scale;
    deliver((running) => running.magnify(delta));
  });
  canvas.addEventListener("gestureend", (event) => {
    event.preventDefault();
    gesture = undefined;
  });
  canvas.addEventListener(
    "wheel",
    (event) => {
      event.preventDefault();
      if (gesture !== undefined && event.ctrlKey) return;
      const { deltaY, deltaMode, ctrlKey } = event;
      deliver((running) => running.wheel(deltaY, deltaMode, ctrlKey));
    },
    { passive: false },
  );
  // Keys anywhere on the page, but those for what's focused; the page's own first; one the app
  // used does nothing else. (One kept for a new app can't say in time, so the browser has it too.)
  window.addEventListener("keydown", (event) => {
    if (keyForFocus(event)) return;
    if (onKey?.(event)) return;
    const { key } = event;
    const bits = modifierBits(event);
    if (deliver((running) => running.key(key, bits))) event.preventDefault();
  });
  // A hidden page asks for no frames (the browser stops sending them) and steps away, so the
  // first frame back has no interval.
  document.addEventListener("visibilitychange", () => {
    const visible = document.visibilityState === "visible";
    deliver((running) => running.setActive(visible));
  });
  new ResizeObserver(() => {
    const next = viewOf(canvas);
    deliver((running) => running.resize(next.width, next.height, next.scale));
  }).observe(canvas);
  return { app: () => app, restarts: () => app.restarts() };
}
