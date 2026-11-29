// The types of cli.js: the `saya` command.

import type { Profile } from "./build.js";

export const USAGE: string;

export interface Command {
  readonly command: string;
  readonly dir: string;
  readonly profile: Profile;
  readonly port: number;
  readonly watch: boolean;
  /** `saya new`'s name, where given. */
  readonly name?: string;
  /** `saya new --local`: on this checkout by path, not on its release's tag. */
  readonly local?: boolean;
  /** `saya ios --test`: the app's tests rather than the app. */
  readonly test?: boolean;
}

export function parseCommand(args: readonly string[]): Command;
export function main(args: readonly string[]): Promise<number>;
