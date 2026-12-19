// saya's page runner, its script half (graphics library plan, checkpoints 3 and 4; L8). The
// module's half is saya-run's `web_app!`, which makes the class this drives: `start`, `frame`,
// `resize`, `insets`, `pointer`, `wheel`, `magnify`, `key`, `blur`, `pointerLock`, `locked`,
// `motion`, `fullscreen`, `pads`, `setActive`, `capture`, `lost` and `restart`. This file is what
// a browser does and the app doesn't: the canvas's size and the screen's safe area over it, the
// DOM's events turned into those calls (keys by their place, pressed and released, and released
// when the window loses the keyboard), the mouse held for looking (pointer lock) and the whole
// screen when the app asks, the gamepads before each frame, the animation frames, the page hidden
// and shown, and a lost GPU device met by starting again, what came meanwhile kept for the new
// app. (The additions plan's checkpoint 2 added the keys' releases, the hold, the screen, the
// pads and the safe area.)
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

/** The numbers one pad takes, flat: its index, the standard layout's 17 buttons, its 4 axes. */
export const PAD_FLAT = 22;

/**
 * The connected pads in the standard layout, flat, as the app's `pads` reads them: from
 * `navigator.getGamepads()`'s list, which holds `null` where a pad was. A pad in another layout
 * isn't passed (its buttons could mean anything).
 */
export function padsFlat(gamepads) {
  const pads = Array.from(gamepads ?? []).filter(
    (pad) => pad && pad.connected !== false && pad.mapping === "standard",
  );
  const flat = new Float32Array(pads.length * PAD_FLAT);
  pads.forEach((pad, n) => {
    const at = n * PAD_FLAT;
    flat[at] = pad.index;
    for (let b = 0; b < 17; b++) flat[at + 1 + b] = pad.buttons[b]?.value ?? 0;
    for (let a = 0; a < 4; a++) flat[at + 18 + a] = pad.axes[a] ?? 0;
  });
  return flat;
}

/**
 * How far in from each of the canvas's edges, in CSS pixels, the screen is clear: the page's safe
 * area (`env(safe-area-inset-*)`, insets from the viewport's edges) over the canvas's place in the
 * viewport. A canvas away from an edge keeps none from it.
 */
export function insetsOf(rect, safe, viewport) {
  return {
    top: clearInset(safe.top - rect.top),
    right: clearInset(rect.right - (viewport.width - safe.right)),
    bottom: clearInset(rect.bottom - (viewport.height - safe.bottom)),
    left: clearInset(safe.left - rect.left),
  };
}

/** An inset kept finite and not below zero. */
function clearInset(n) {
  return Math.max(0, Number.isFinite(n) ? n : 0);
}

/** The page's safe area, read from CSS (`env(safe-area-inset-*)`, which a phone's browser fills in
 * where the page's viewport says `viewport-fit=cover`); none where there's no document to ask. */
function safeArea() {
  const none = { top: 0, right: 0, bottom: 0, left: 0 };
  if (typeof document?.createElement !== "function" || !document.body) return none;
  const probe = document.createElement("div");
  probe.style.cssText =
    "position:fixed;inset:0;visibility:hidden;pointer-events:none;" +
    "padding:env(safe-area-inset-top) env(safe-area-inset-right) " +
    "env(safe-area-inset-bottom) env(safe-area-inset-left)";
  document.body.appendChild(probe);
  const style = getComputedStyle(probe);
  const area = {
    top: parseFloat(style.paddingTop) || 0,
    right: parseFloat(style.paddingRight) || 0,
    bottom: parseFloat(style.paddingBottom) || 0,
    left: parseFloat(style.paddingLeft) || 0,
  };
  probe.remove();
  return area;
}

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
 * - `trace(event)`: each call the runner makes on the app, and each restart's course, for a page
 *   test that wants to know what reached the app in what order (soccer-sim's wish: a flake on
 *   SwiftShader, which loses a live page's device about once a second, was a question of which
 *   call came when, to which app). An app's call is `{ call, args, result, state, restarts }`, its
 *   `state` "delivered", "kept" (while the app starts again, for it after), "dropped" (kept
 *   already as many as the runner keeps) or "replayed" (kept, then handed to the new app); frames
 *   are "frame" and the pads "pads". A restart is `{ call: "restart", state, restarts }`: "begun"
 *   when the device is found lost, "done", or "failed" with its `error` and `attempt`. `restarts`
 *   is the runner's own count at the time. Queries the runner makes each frame (whether the app is
 *   lost, wants the mouse held or the whole screen) aren't traced.
 *
 * Returns a handle whose `app()` is the app (the same object throughout: a lost device starts it
 * again in place), whose `restarts()` counts the times it was started again (the runner's own
 * count, right while a restart runs, when the app has no driver to ask), and whose `restarting()`
 * says whether one runs now.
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
    trace,
  } = options;
  const view = viewOf(canvas);
  const app =
    typeof start.start === "function"
      ? await start.start(canvas, view.width, view.height, view.scale, offscreen, query)
      : await start(canvas, view, offscreen);
  if (offscreen && onCapture) {
    const { width, height } = captureSize(viewOf(canvas));
    onCapture(app, await app.capture(width, height), { width, height });
    return { app: () => app, restarts: () => 0, restarting: () => false };
  }

  let stopped = false;
  let restarting = false;
  /** How many times the app was started again: the runner's own count. */
  let restarts = 0;
  /** Writes `call`'s `state` (and `more`) to the page's trace, if it keeps one. */
  const traced = (call, state, more = {}) => trace?.({ call, state, restarts, ...more });
  const stop = (error) => {
    stopped = true;
    onError?.(error);
  };

  /** Calls that came while the app was being started again, for it once it runs, in order. */
  const queued = [];
  /** Calls the app's `name` with `args`, or keeps the call for when it runs again while it starts
   * (`replayed`: handing it a kept one). Returns what the call did, or false for a call kept. */
  const deliver = (name, args, replayed = false) => {
    if (stopped) return false;
    if (restarting) {
      const kept = queued.length < MOST_QUEUED;
      if (kept) queued.push([name, args]);
      traced(name, kept ? "kept" : "dropped", { args });
      return false;
    }
    const result = app[name](...args);
    traced(name, replayed ? "replayed" : "delivered", { args, result });
    return result;
  };

  /** A lost device: the app started again on a new device on the same canvas, carrying over
   * what it can (its `restart()`), and what came meanwhile handed to it. Just after a loss the
   * browser can have no adapter to give (Chrome's software GPU had none for a moment), so a
   * restart that fails is tried again, a little later each time, before the runner gives up. */
  async function restart() {
    restarting = true;
    traced("restart", "begun");
    for (let attempt = 1; ; attempt++) {
      try {
        await app.restart();
        restarts++;
        traced("restart", "done");
        break;
      } catch (error) {
        traced("restart", "failed", { error, attempt });
        if (attempt >= RESTART_TRIES) {
          stop(error);
          break;
        }
        await new Promise((resolve) => setTimeout(resolve, RESTART_WAIT_MS * 2 ** (attempt - 1)));
      }
    }
    restarting = false;
    for (const [name, args] of queued.splice(0)) deliver(name, args, true);
  }

  /** Seconds for a pointer event: the page's clock, or its own. */
  const pointerClock = clock ?? pageClock;

  // The mouse held for the app's looking (pointer lock): taken on a press while the app wants
  // it, since a browser gives it only then; let go when the app stops wanting it, and by the
  // browser itself on Escape. The app hears each change.
  const held = () => document.pointerLockElement === canvas;
  let locked = false;
  document.addEventListener?.("pointerlockchange", () => {
    if (held() === locked) return;
    locked = held();
    deliver("locked", [locked]);
  });
  // The whole screen, when the app's answer changes: entered on the next press or key (the only
  // times a browser allows it), left at once. Left by the browser's own key, it stays left until
  // the app's answer changes again.
  let fullscreen = false;
  let fullscreenWanted = false;
  const enterFullscreen = () => {
    if (!fullscreenWanted) return;
    fullscreenWanted = false;
    if (document.fullscreenElement) return;
    document.documentElement?.requestFullscreen?.()?.catch?.(() => {});
  };
  /** After each frame: what the app asks of the mouse and the screen now. */
  const askedAfterFrame = () => {
    if (locked && !app.pointerLock()) document.exitPointerLock?.();
    const wanted = app.fullscreen();
    if (wanted === fullscreen) return;
    fullscreen = wanted;
    fullscreenWanted = wanted;
    if (!wanted && document.fullscreenElement) document.exitFullscreen?.()?.catch?.(() => {});
  };
  // Gamepads, before each frame: every one connected in the standard layout, and once more with
  // none after the last goes.
  let hadPads = false;
  const readPads = () => {
    const pads = padsFlat(navigator.getGamepads?.());
    if (pads.length === 0 && !hadPads) return;
    hadPads = pads.length > 0;
    app.pads(pads);
    traced("pads", "delivered", { args: [pads] });
  };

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
          readPads();
          beforeFrame?.(app, now);
          const first = app.frame(now);
          traced("frame", "delivered", { args: [now], result: first });
          onFrame?.(app, first, now);
          askedAfterFrame();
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
    // Held, the mouse turns the app by its motion; its position stays where the hold began.
    if (locked && phase === PHASE.move) {
      const { movementX, movementY } = event;
      deliver("motion", [movementX, movementY]);
      return;
    }
    if (phase === PHASE.down) {
      canvas.setPointerCapture(event.pointerId);
      enterFullscreen();
      const asked = !locked && !restarting && !stopped && event.pointerType === "mouse";
      if (asked && app.pointerLock()) canvas.requestPointerLock?.()?.catch?.(() => {});
    }
    const args = [
      phase,
      event.pointerId,
      event.pointerType,
      event.button,
      ...at(event),
      pointerClock(),
      modifierBits(event),
    ];
    deliver("pointer", args);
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
    deliver("magnify", [delta]);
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
      deliver("wheel", [deltaY, deltaMode, ctrlKey]);
    },
    { passive: false },
  );
  // Keys anywhere on the page, pressed and released, but those for what's focused; the page's own
  // presses first; one the app used does nothing else. (One kept for a new app can't say in time,
  // so the browser has it too.) The app reads a key by its place (`code`) or by what it prints
  // (`key`).
  const keyEvent = (down) => (event) => {
    if (keyForFocus(event)) return;
    if (down) {
      enterFullscreen();
      if (onKey?.(event)) return;
    }
    const { code, key } = event;
    const bits = modifierBits(event);
    if (deliver("key", [code, key, down, bits])) event.preventDefault();
  };
  window.addEventListener("keydown", keyEvent(true));
  window.addEventListener("keyup", keyEvent(false));
  // Another window or tab took the keyboard: every key the app holds is released.
  window.addEventListener("blur", () => deliver("blur", []));
  // A hidden page asks for no frames (the browser stops sending them) and steps away, so the
  // first frame back has no interval.
  document.addEventListener("visibilitychange", () => {
    const visible = document.visibilityState === "visible";
    deliver("setActive", [visible]);
  });
  // The safe area over the canvas, now and whenever the canvas or the window changes size (a phone
  // turned), passed only when it changes.
  let insets = { top: 0, right: 0, bottom: 0, left: 0 };
  const passInsets = () => {
    if (typeof canvas.getBoundingClientRect !== "function") return;
    const next = insetsOf(canvas.getBoundingClientRect(), safeArea(), {
      width: window.innerWidth,
      height: window.innerHeight,
    });
    if (["top", "right", "bottom", "left"].every((edge) => next[edge] === insets[edge])) return;
    insets = next;
    deliver("insets", [next.top, next.right, next.bottom, next.left]);
  };
  passInsets();
  new ResizeObserver(() => {
    const next = viewOf(canvas);
    deliver("resize", [next.width, next.height, next.scale]);
    passInsets();
  }).observe(canvas);
  window.addEventListener("resize", passInsets);
  return { app: () => app, restarts: () => restarts, restarting: () => restarting };
}
