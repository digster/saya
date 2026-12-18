// The types of new.js (`@saya/tools/new`): a new saya project, made from saya's example.

/** This checkout of saya: its workspace, its example and these tools. */
export const SAYA_DIR: string;
export const EXAMPLE_DIR: string;
export const TEMPLATE_DIR: string;
export function toolchainFor(toolchain: string): string;
export const LEFTOVER: RegExp;

/** A name's spellings: the crate's, Rust's and C's, upper case, Swift's types'. */
export interface Names {
  readonly kebab: string;
  readonly snake: string;
  readonly upper: string;
  readonly pascal: string;
}
export function namesFor(name: string): Names;
export function namesInUse(exampleDir?: string): Set<string>;
export function checkName(name: string, exampleDir?: string): void;
export function renameText(text: string, names: Names): string;
export function exampleFiles(dir?: string, skipped?: ReadonlySet<string>): string[];

export function sectionEntries(toml: string, section: string): Map<string, string>;
export function parseSpec(spec: string): [string, string][];
export function writeSpec(entries: readonly (readonly [string, string])[]): string;
/** Where a project gets saya's crates: a checkout by path from the project, or a repository's tag. */
export type SayaSource = string | { readonly git: string; readonly tag: string };
export function inheritSpec(
  shared: string,
  local: readonly (readonly [string, string])[],
  saya: SayaSource,
): string;
export function manifestFor(
  exampleToml: string,
  workspaceToml: string,
  saya: SayaSource,
  names: Names,
): string;
export function pathTo(from: string, to: string): string;

/** A release of saya: its version, the tag projects depend on, and the repository it lives in. */
export interface Release {
  readonly version: string;
  readonly tag: string;
  readonly repository: string;
}
export function sayaRelease(sayaDir?: string): Release;
export function packageSpec(release: Release, dir: string): string;
export function tagsAt(dir: string): string[] | undefined;

export interface Edit {
  readonly file: string;
  readonly from: string;
  readonly to: string;
}
export function projectEdits(names: Names): Edit[];
export function fillTemplate(text: string, values: Readonly<Record<string, string>>): string;

export interface Made {
  readonly dir: string;
  readonly names: Names;
  readonly files: string[];
  /** Whether cargo trimmed the copied lockfile to the project's own graph. */
  readonly lockfileTrimmed: boolean;
  /** The release it depends on; undefined for a project made `local`. */
  readonly release: Release | undefined;
  /** Whether this checkout is at the release's tag; undefined where it can't tell, or `local`. */
  readonly atRelease: boolean | undefined;
  /**
   * Past the tag, the files the project copies or builds on that differ from it (none, or some);
   * undefined at the tag, `local`, or where git can't say (the tag not fetched).
   */
  readonly differing: string[] | undefined;
}
/** What a project copies or builds on, as paths in saya's repository. */
export function releasePaths(exampleDir?: string, sayaDir?: string): string[];
/** The files under `paths` differing from `tag` in the checkout at `dir`; undefined where git can't say. */
export function differingFrom(
  dir: string,
  tag: string,
  paths: readonly string[],
): string[] | undefined;
/** What `saya new` says of a project made past its tag, and how loudly. */
export function pastTagNote(
  made: Pick<Made, "atRelease" | "release" | "differing">,
): { readonly level: "warn" | "info"; readonly text: string } | undefined;
export function trimLockfile(dir: string): boolean;
export function makeProject(options: {
  readonly dir: string;
  readonly name?: string | undefined;
  /** On this checkout by path, not on its release's tag. */
  readonly local?: boolean;
  /** The release to depend on; this checkout's ({@link sayaRelease}) by default. */
  readonly release?: Release;
  readonly exampleDir?: string;
  readonly sayaDir?: string;
}): Made;
