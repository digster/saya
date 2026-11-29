// The types of saya's page runner (`runner.js`), for a page written in TypeScript (Rubirium's lab).

/** The view: a canvas's size in CSS pixels, and the screen's device pixels for each. */
export interface View {
  readonly width: number;
  readonly height: number;
  readonly scale: number;
}

/** What the runner calls on an app: the class `web_app!` makes, as wasm-bindgen generates it. */
export interface RunnerApp {
  frame(nowSec: number): boolean;
  resize(width: number, height: number, scale: number): void;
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
  key(key: string, modifiers: number): boolean;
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
}

/** The app running: the same object throughout, and how many times it was started again. */
export interface Running<A extends RunnerApp> {
  app(): A;
  restarts(): number;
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
export function pageClock(): number;

export const RESTART_TRIES: number;
export const RESTART_WAIT_MS: number;
export const MOST_QUEUED: number;
export const PHASE: { readonly down: 0; readonly move: 1; readonly up: 2; readonly cancel: 3 };
