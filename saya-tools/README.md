# @saya/tools

The tools a **saya** project works with (Rubirium's graphics library plan, checkpoint 6, and its
own plan, `docs/plan/template-plan.html` there): the page's WebAssembly build, a server that
rebuilds and reloads on a save, the stills on a software GPU, `saya new`, the iOS app in a
simulator, and the `saya` command over them. saya's example and every project made from it use all
of it; Rubirium's lab uses the build, the watch and the stills.

A project installs it from saya's repository at a release's tag
(`"@saya/tools": "github:digster/saya#v0.4.0&path:/saya-tools"`); it brings `@saya/run` from the
same tag.

Plain JavaScript modules with hand-kept declarations (`*.d.ts`), as `@saya/run` is: Node runs them
from anywhere, a package installed under `node_modules` included, with no build.

## The command

From a project's folder (or naming it):

```bash
saya build
```

```bash
saya serve
```

```bash
saya new ../orbit
```

```bash
saya ios
```

- `saya build [dir] [--release]` builds the project's library for the page into `web/pkg/`, and
  copies the project's `assets/` beside the page (`web/assets/`, dotfiles left behind), so `web/`
  is the whole page to put on a server.
- `saya serve [dir] [--release] [--port N] [--no-watch]` builds it, serves `web/` at
  http://localhost:5180/ with `@saya/run` beside it at `/saya-run/` and the project's `assets/` at
  `/assets/` (where saya-run's `files::read` fetches a file by name), and rebuilds and reloads every
  open page on a save to the crate or to any local crate its build reads (a sibling in its
  workspace, or saya's own crates for a project made `--local`), as `cargo metadata` lists them (a
  failed build shows cargo's errors over the page until the next good one; a save to an asset
  reloads it too).
  `--no-watch` serves the page exactly as it is on disk, as the stills want.
- `saya new <dir> [--name N] [--local]` makes a project from saya's example (below).
- `saya ios [dir] [--test]` builds the project's iOS app and opens it in a simulator, or runs its
  unit and UI tests there; a Mac with Xcode.

In saya's repository, `pnpm example:web` is `saya serve saya-example`.

## The modules

| Module                | What it holds                                                                                                                                                                                                                                                        |
| --------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `@saya/tools/build`   | One cargo build for wasm32 of every crate asked for, then wasm-bindgen's module and glue; the check that the wasm-bindgen CLI is the crate's version, naming the command that installs the right one                                                                 |
| `@saya/tools/project` | A project as cargo describes it (`cargo metadata`): its crate, its module's name, the workspace's lockfile and target folder, its page's folders                                                                                                                     |
| `@saya/tools/watch`   | Which saves count as a crate's sources, the paths to watch, a watcher on Node's own `fs.watch`, and the coalescing that turns a burst of saves into one build                                                                                                        |
| `@saya/tools/serve`   | The page server: files only, from localhost, mounts beside the page, and the reload over server-sent events (`/__saya/events`, its script `/__saya/reload.js`)                                                                                                       |
| `@saya/tools/stills`  | The browser on SwiftShader (`softwareGpu`), a Playwright project of stills (`stillsProject`), `saya serve` as its web server (`pageServer`), and what a still does: `assertSoftwareGpu`, `canvasRgba`, `png`, `expectStill` (every pixel with `SAYA_STILLS_EXACT=1`) |
| `@saya/tools/new`     | `saya new`: the example copied and renamed, its manifest made its own, the template's files                                                                                                                                                                          |
| `@saya/tools/ios`     | Picking a simulator, building, installing and opening the app, showing the simulator (the Simulator app, or Xcode 27's Device Hub), and its tests                                                                                                                    |

Playwright is an optional peer: a project that has stills installs it. `pngjs` writes a still's
picture.

## saya new

`saya new ../orbit` (a name of lowercase words joined by hyphens, never saya's own, a Rust keyword, or one whose type form the example's code or SwiftUI already uses, as `app` would make `impl App for App`) copies `saya-example` as it stands and renames it: every spelling of its
name (`saya-example`, `saya_example`, `SAYA_EXAMPLE`, `SayaExample`, the types `Example…`, and
"saya's example" in prose) becomes the project's, in the files and their paths. There's no
template copy of the example to fall behind it. The project's own files the example doesn't have
(its `package.json` with `pnpm dev`, `pnpm window`, `pnpm ios`, `pnpm stills` and `pnpm test`, its
stills' config and first still, its README and `.gitignore`) are `template/`.

The crate becomes a workspace of its own: the workspace's package fields and dependency specs are
written into its manifest, with the workspace's release profile. saya's crates come from saya's
repository at this checkout's release tag (`{ git = "https://github.com/digster/saya", tag =
"v0.4.0" }`), and `@saya/tools` from the same tag; with `--local` both come from this checkout by
path instead (relative from beside it, absolute from elsewhere), for working on saya itself, as
saya's own tests make projects. A checkout that isn't at its tag warns, since the project would
copy a newer example than the crates it builds on, and names the files of the example, the crates
it builds on and the tools that differ from the tag (or says none do, where the tag is fetched). The lockfile is the workspace's, trimmed by
`cargo update --workspace` to the project's own graph at the versions saya is tested with (on a
tag that needs the tag fetched; where it can't be, the first build trims it), and the project pins
the Rust saya is built with (its own `rust-toolchain.toml`). The few edits that aren't renames (where the iOS app finds the workspace, its bundle
identifier) are exact replacements that fail if the example's text moves, so a change to the
example the template must follow shows as a failing test.

## Tests

`pnpm test:unit` runs the package's own (`test/`, the `saya-tools` Vitest project), and
`pnpm --filter @saya/tools typecheck` checks them against the declarations. `pnpm test:example`
includes `tests/example/template.spec.ts`: a project made into a scratch folder, its crate's tests
run, its page served, and its first still compared with the example's own opening still. And
`test/guide.test.ts` makes a project and applies the guide's walk-through
(`saya-guide/8-a-second-example.md`) from its own code blocks, each of which must find its
text once, so the guide follows the example.
