// The types of stills.js (`@saya/tools/stills`): a saya project's stills, for Playwright.

import type { Page, PlaywrightTestOptions, Project } from "@playwright/test";

export const SOFTWARE_GPU_ARGS: readonly string[];
/** The flags for `platform` (this one's by default): the compositor on Vulkan SwiftShader on Linux. */
export function softwareGpuArgs(platform?: string): string[];
export const SOFTWARE_GPU: "swiftshader";
export const SNAPSHOT_PATHS: string;
export const STILL_MATCH: { readonly threshold: number; readonly maxDiffPixelRatio: number };
export const SAYA_BIN: string;

export function softwareGpu(options?: {
  readonly executablePath?: string | undefined;
}): Partial<PlaywrightTestOptions> & { launchOptions: { args: string[]; executablePath?: string } };

export interface StillsProjectOptions {
  readonly name?: string;
  readonly testDir: string;
  readonly testMatch?: string;
  readonly viewport: { readonly width: number; readonly height: number };
  readonly baseURL: string;
  readonly use?: Partial<PlaywrightTestOptions>;
  readonly workers?: number;
  readonly timeout?: number;
  readonly expectTimeout?: number;
}
export function stillsProject(options: StillsProjectOptions): Project;

export interface PageServer {
  readonly command: string;
  readonly url: string;
  readonly reuseExistingServer: boolean;
  readonly timeout: number;
  readonly stdout: "pipe";
}
export function pageServer(options: {
  readonly dir: string;
  readonly port: number;
  readonly release?: boolean;
}): PageServer;

export function adapterArchitecture(page: Page): Promise<string>;
export function assertSoftwareGpu(page: Page): Promise<void>;
export function canvasRgba(page: Page, selector?: string): Promise<number[]>;
export function png(
  rgba: ArrayLike<number> & { readonly length: number },
  width: number,
  height: number,
  options?: { readonly alpha?: boolean },
): Buffer;

/** The environment variable that holds every still to every pixel. */
export const EXACT_STILLS: "SAYA_STILLS_EXACT";
/** Whether `env` (the process's by default) asks for exact stills. */
export function exactStills(env?: Record<string, string | undefined>): boolean;
/** An RGBA picture, as pngjs reads one. */
export interface Pixels {
  readonly width: number;
  readonly height: number;
  readonly data: ArrayLike<number>;
}
/** How many pixels differ to the byte, and the first (null for another size, or none). */
export function differingPixels(
  actual: Pixels,
  expected: Pixels,
): { readonly count: number; readonly first: { readonly x: number; readonly y: number } | null };
/** Whether `expectStill` compares every pixel itself. */
export function comparesExactly(how: {
  readonly env?: Record<string, string | undefined>;
  readonly recorded: boolean;
  readonly updateSnapshots: string;
}): boolean;
/**
 * Compares `picture` with the still recorded as `name`, inside a Playwright test: by the project's
 * `toMatchSnapshot` options, or every pixel with `SAYA_STILLS_EXACT=1`.
 */
export function expectStill(
  picture: Buffer,
  name: string,
  env?: Record<string, string | undefined>,
): Promise<void>;
