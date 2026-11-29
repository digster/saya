// The types of build.js (`@saya/tools/build`): a crate built for the page.

export type Profile = "dev" | "release";
export type Stdio = "inherit" | "pipe";

export const TARGET: "wasm32-unknown-unknown";

export class WasmBuildError extends Error {
  readonly output: string;
  constructor(message: string, output?: string);
}

export function parseCliVersion(output: string): string | undefined;
export function parsePinnedVersion(cargoToml: string): string | undefined;
export function lockedVersion(cargoLock: string, name: string): string | undefined;
export function installHint(version: string | undefined): string;

export interface CargoOptions {
  readonly manifest: string;
  readonly crates: readonly string[];
  readonly profile: Profile;
  readonly lib?: boolean;
}
export function cargoArgs(options: CargoOptions): string[];
export function wasmFile(targetDir: string, profile: Profile, artifact: string): string;

export interface BindgenOptions {
  readonly profile: Profile;
  readonly outDir: string;
  readonly outName: string;
  readonly wasm: string;
  readonly removeNames?: boolean;
}
export function bindgenArgs(options: BindgenOptions): string[];

export interface RunResult {
  readonly code: number | null;
  readonly output: string;
}
export function run(
  command: string,
  args: readonly string[],
  cwd: string,
  stdio?: Stdio,
): Promise<RunResult>;
export function checkBindgen(version: string | undefined, cwd?: string): Promise<void>;

/** One page module: its crate, the artifact cargo names after it, and where it's written. */
export interface WasmModule {
  readonly crate: string;
  readonly artifact: string;
  readonly outDir: string;
  /** Drop a release module's function names. */
  readonly removeNames?: boolean;
}

export interface BuildOptions {
  readonly cwd: string;
  readonly manifest: string;
  readonly targetDir: string;
  readonly profile: Profile;
  readonly modules: readonly WasmModule[];
  readonly stdio?: Stdio;
  readonly bindgenVersion?: string | undefined;
  readonly lib?: boolean;
}
export interface BuildResult {
  readonly profile: Profile;
  readonly durationMs: number;
}
export function buildWasm(options: BuildOptions): Promise<BuildResult>;
