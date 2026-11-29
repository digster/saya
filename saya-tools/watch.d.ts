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
export function rustWatchPaths(root: string): string[];
export function watchRust(root: string, onChange: (file: string) => void): { close(): void };
