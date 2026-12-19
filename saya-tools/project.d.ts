// The types of project.js (`@saya/tools/project`): a saya project as the command finds it.

import type { BuildResult, Profile, Stdio } from "./build.js";

export interface Project {
  /** The project's folder: its crate's manifest and its page. */
  readonly root: string;
  /** The crate's package name (`saya-example`). */
  readonly name: string;
  /** The library's artifact, which names the page's module (`saya_example`). */
  readonly artifact: string;
  readonly manifest: string;
  readonly workspaceRoot: string;
  readonly lockfile: string;
  /** cargo's target folder, the workspace's. */
  readonly targetDir: string;
  /** The page (`web/`) and where its module is written (`web/pkg/`). */
  readonly webDir: string;
  readonly pkgDir: string;
  /** The project's own files (`assets/`), and their copy beside the page (`web/assets/`). */
  readonly assetsDir: string;
  readonly webAssetsDir: string;
}

/** What `cargo metadata --no-deps` answers, as far as a project needs it. */
export interface CargoMetadata {
  readonly packages: readonly {
    readonly name: string;
    readonly manifest_path: string;
    readonly targets: readonly { readonly name: string; readonly kind: readonly string[] }[];
  }[];
  readonly workspace_root: string;
  readonly target_directory: string;
}

/** What `cargo metadata` answers with the dependencies resolved, as far as finding local crates needs. */
export interface ResolvedMetadata {
  readonly packages: readonly {
    readonly id: string;
    readonly manifest_path: string;
    /** Where it comes from (a registry, a git repository), or null for a local crate. */
    readonly source?: string | null;
  }[];
  readonly resolve?: {
    readonly nodes: readonly {
      readonly id: string;
      readonly deps: readonly {
        readonly pkg: string;
        readonly dep_kinds: readonly { readonly kind: string | null }[];
      }[];
    }[];
  } | null;
}

export function projectFrom(metadata: CargoMetadata, dir: string): Project;
/** The folders of the local crates the package at `manifest` builds on, itself first. */
export function localCrates(metadata: ResolvedMetadata, manifest: string): string[];
/** The local crates `project`'s page build reads, asking cargo. Throws when cargo can't answer. */
export function readLocalCrates(project: Project): string[];
export function readProject(dir: string): Project;
export function bindgenVersionOf(project: Project): string | undefined;
/** Copies `assets/` to `web/assets/` (dotfiles left behind); whether there was one to copy. */
export function copyAssets(project: Project): boolean;
export function buildProject(
  project: Project,
  options?: { readonly profile?: Profile; readonly stdio?: Stdio },
): Promise<BuildResult>;
