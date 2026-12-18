// The types of saya's page runner (`runner.js`), for a page written in TypeScript (Rubirium's lab).

/** The view: a canvas's size in CSS pixels, and the screen's device pixels for each. */
export interface View {
  readonly width: number;
  readonly height: number;
  readonly scale: number;
}

/** How far in from each of a canvas's edges, in CSS pixels, the screen is clear. */
export interface Insets {
  readonly top: number;
  readonly right: number;
  readonly bottom: number;
  readonly left: number;
}

/** What the runner calls on an app: the class `web_app!` makes, as wasm-bindgen generates it. */
export interface RunnerApp {
  frame(nowSec: number): boolean;
  resize(width: number, height: number, scale: number): void;
  insets(top: number, right: number, bottom: number, left: number): void;
  pointer(
    phase: number,
    id: number,
    kind: string,
    button: number,
    x: number,
    y: number,
    timeSec: number,
    modifiers: number,
  ): void;
  wheel(deltaY: number, deltaMode: number, pinch: boolean): void;
  magnify(delta: number): void;
  key(code: string, key: string, down: boolean, modifiers: number): boolean;
  blur(): void;
  pointerLock(): boolean;
  locked(locked: boolean): void;
  motion(dx: number, dy: number): void;
  fullscreen(): boolean;
  pads(values: Float32Array): void;
  setActive(active: boolean): void;
  capture(width: number, height: number): Promise<Uint8Array>;
  lost(): boolean;
  restart(): Promise<unknown>;
  restarts(): number;
}

/** A class `web_app!` made, started from the page's query string. */
export interface RunnerClass<A extends RunnerApp> {
  start(
    canvas: HTMLCanvasElement,
    width: number,
    height: number,
    scale: number,
    offscreen: boolean,
    query: string,
  ): Promise<A>;
}

/** A start of the page's own (a class made with `own start`). */
export type RunnerStart<A extends RunnerApp> = (
  canvas: HTMLCanvasElement,
  view: View,
  offscreen: boolean,
) => Promise<A>;

export interface RunOptions<A extends RunnerApp> {
  readonly query?: string;
  readonly offscreen?: boolean;
  readonly captureSize?: (view: View) => { width: number; height: number };
  readonly onCapture?: (
    app: A,
    rgba: Uint8Array,
    size: { readonly width: number; readonly height: number },
  ) => void;
  readonly clock?: () => number;
  readonly beforeFrame?: (app: A, nowSec: number) => void;
  readonly onFrame?: (app: A, first: boolean, nowSec: number) => void;
  readonly onKey?: (event: KeyboardEvent) => boolean;
  readonly onError?: (error: unknown) => void;
  /** Each call the runner makes on the app, and each restart's course, for a page's trace. */
  readonly trace?: (event: TraceEvent) => void;
}

/**
 * One line of the runner's trace: a call on the app (`call` its method's name, `frame` and `pads`
 * among them) and what became of it, or a restart's course (`call` "restart"). `restarts` is the
 * runner's own count at the time.
 */
export interface TraceEvent {
  readonly call: string;
  readonly state: "delivered" | "kept" | "dropped" | "replayed" | "begun" | "done" | "failed";
  readonly restarts: number;
  /** A call's arguments, as the app was (or will be) given them. */
  readonly args?: readonly unknown[];
  /** What a delivered or replayed call returned. */
  readonly result?: unknown;
  /** A failed restart's error, and which try it was. */
  readonly error?: unknown;
  readonly attempt?: number;
}

/** The app running: the same object throughout, how many times it was started again (the
 * runner's own count), and whether it's being started again now. */
export interface Running<A extends RunnerApp> {
  app(): A;
  restarts(): number;
  restarting(): boolean;
}

export function run<A extends RunnerApp>(
  start: RunnerClass<A> | RunnerStart<A>,
  canvas: HTMLCanvasElement,
  options: RunOptions<A>,
): Promise<Running<A>>;

export function modifierBits(event: {
  readonly shiftKey: boolean;
  readonly ctrlKey: boolean;
  readonly metaKey: boolean;
  readonly altKey: boolean;
  readonly repeat?: boolean;
}): number;

export function keyForFocus(event: KeyboardEvent): boolean;
export function viewOf(canvas: HTMLCanvasElement): View;

/** A gamepad as `navigator.getGamepads()` gives it, as far as the runner reads it. */
export interface GamepadLike {
  readonly index: number;
  readonly connected?: boolean;
  readonly mapping: string;
  readonly buttons: readonly { readonly value: number }[];
  readonly axes: readonly number[];
}

/** The connected pads in the standard layout, flat: `PAD_FLAT` numbers each. */
export function padsFlat(gamepads: Iterable<GamepadLike | null> | null | undefined): Float32Array;
export const PAD_FLAT: number;

/** The safe area over a canvas: its rectangle, the page's safe area and the viewport's size. */
export function insetsOf(
  rect: {
    readonly top: number;
    readonly right: number;
    readonly bottom: number;
    readonly left: number;
  },
  safe: Insets,
  viewport: { readonly width: number; readonly height: number },
): Insets;
export function pageClock(): number;

export const RESTART_TRIES: number;
export const RESTART_WAIT_MS: number;
export const MOST_QUEUED: number;
export const PHASE: { readonly down: 0; readonly move: 1; readonly up: 2; readonly cancel: 3 };
