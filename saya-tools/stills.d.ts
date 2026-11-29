// The types of stills.js (`@saya/tools/stills`): a saya project's stills, for Playwright.

import type { Page, PlaywrightTestOptions, Project } from "@playwright/test";

export const SOFTWARE_GPU_ARGS: readonly string[];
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
