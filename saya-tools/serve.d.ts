// The types of serve.js (`@saya/tools/serve`): a saya project's page, served as it is.

import type { Server } from "node:http";
import type { Profile } from "./build.js";
import type { Project } from "./project.js";

export const DEFAULT_PORT: number;
export const EVENTS_PATH: string;
export const RELOAD_PATH: string;
export const RUNNER_MOUNT: string;
export const ASSETS_MOUNT: string;
export const RELOAD_SCRIPT: string;

export function contentType(path: string): string;
export function fileFor(dir: string, urlPath: string): string | undefined;
export function fileForRequest(
  dir: string,
  mounts: Readonly<Record<string, string>>,
  urlPath: string,
): string | undefined;
export function runnerFolder(): string;
export function withReload(html: string): string;

export interface PageServer {
  readonly server: Server;
  listen(port: number, host?: string): Promise<number>;
  send(event: string, data?: unknown): void;
  readonly listening: number;
  close(): Promise<void>;
}
export function createPageServer(options: {
  readonly dir: string;
  readonly mounts?: Readonly<Record<string, string>>;
  readonly reload?: boolean;
}): PageServer;

export interface Log {
  readonly info?: (line: string) => void;
  readonly error?: (line: string) => void;
}
export interface ServeOptions {
  readonly port?: number;
  readonly host?: string;
  readonly profile?: Profile;
  readonly watch?: boolean;
  readonly log?: Log;
}
export function serveProject(
  project: Project,
  options?: ServeOptions,
): Promise<{ readonly port: number; close(): Promise<void> }>;
