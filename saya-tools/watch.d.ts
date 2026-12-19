// The types of watch.js (`@saya/tools/watch`): rebuilding on a save.

export interface Coalesced {
  /** Requests a run. Cheap to call many times in a row. */
  trigger(): void;
  /** Resolves when no run is pending or in flight. Mainly for tests. */
  idle(): Promise<void>;
  /** Cancels any pending (not yet started) run. */
  cancel(): void;
}

export function coalesce(
  task: () => Promise<void>,
  settleMs: number,
  onError: (error: unknown) => void,
): Coalesced;

export function isRustSource(root: string, file: string): boolean;
/** What to watch under `root`, and in `crates` (local crates its build reads) beside it. */
export function rustWatchPaths(root: string, crates?: readonly string[]): string[];
/** Hears each save of a Rust source under `root` or in one of `crates`. */
export function watchRust(
  root: string,
  onChange: (file: string) => void,
  crates?: readonly string[],
): { close(): void };
