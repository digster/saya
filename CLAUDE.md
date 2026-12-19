# saya

## Handover

A handover is open: `HANDOVER.md` (19 December), the release of saya 0.5.0 from the user's Mac.
A session on the Mac reads it first and does what it says; its last step removes the file and this
section.

## Asking the user to run something

Whenever you ask the user to run anything (a check on their Mac, a test, the example), give the
exact command or commands, each in its own block, in the order to run them, with where to look for
the result. Never name a step ("the Mac's checks") without its command.

## What saya is

A graphics library other projects build on: crates on wgpu (`saya-*`), two script packages
(`@saya/run` in `saya-run/web/`, `@saya/tools` in `saya-tools/`), an example that's also the
template (`saya-example`), and a guide (`saya-guide/`). It grew out of Rubirium's renderer
(github.com/digster/rubirium), whose graphics library plan (`docs/plan/graphics-library-plan.html`
there) built it; comments naming "the plan" and its checkpoints mean that one. ARCHITECTURE.md
says how the parts fit.

- No saya crate depends on a Rubirium crate (`rubi-`), and nothing in saya is named for Rubirium:
  each crate's `tests/boundaries.rs` holds its dependencies, and a made project inherits whatever
  the example carries.
- The example (`saya-example`) depends on saya alone. A change to a crate is checked with it:
  `cargo test -p saya-example` (draws it on lavapipe here) and `pnpm test:example` (its page, its
  five stills on SwiftShader, and a project made from it by `saya new`). The example's look is
  `src/look.rs`; re-record its stills (`pnpm --filter @saya/e2e test --update-snapshots`) only for a
  change meant to alter it, and look at each.
- The walk (`saya-walk`) is saya's second example: where the additions plan's parts are shown
  working, never a template. It depends on saya alone and turns on saya-run's `pads` feature
  (libudev's headers on Linux). A change to it is checked with `cargo test -p saya-walk` and
  `pnpm test:walk` (its page steered by real keys, the mouse and a made-up pad, and its stills,
  `tests/walk/`); re-record its stills (`pnpm test:walk --update-snapshots`) only for a change meant
  to alter them, and look at each. Its iOS app (`saya-walk/ios/`) was made from the example's and
  is kept as the example's is (below); `pnpm check:ios` runs it on the Mac.
- A project asks the device for the inter-stage variables its shaders use, never WebGPU's default
  16: the iOS simulator offers 15 and won't give a device asked for more. The example's is
  `saya_example::INTER_STAGE_VARIABLES`, under a test that counts its shaders.
- Moving shader code into saya-wgsl changes the text, and so the fingerprint, of every shader that
  imports it, though nothing draws differently. Record those fingerprints again only in a commit
  that moves code and shows the frames identical (the example's captures before and after, and its
  stills; and Rubirium's, when it takes the release).

## The additions plan

saya's own plans are in `docs/plan/`. The first is the additions plan
(`docs/plan/library-additions-plan.html`): what a small 3D game still needs from the library, in
eleven checkpoints built in the cloud, the first of them the move to wgpu 31, and one on the
user's Mac at the end, with an engine-lite layer, Windows and Android listed for future
consideration. The user approved it on 8 December, the open decisions as recommended. Its
decisions are A1 to A15, and a comment that means it says "additions plan, checkpoint 3". Every
checkpoint is done, by the user's word on 8 December, with `v0.3.0` and `v0.4.0` released. While
it was being built:

- Go from one checkpoint to the next without waiting for the user, and say at each what was built,
  what was checked and what's left for their Mac. Every check that needs the Mac, a phone or a pad
  waits for checkpoint 12, and nothing is tagged before it.
- Shape a part for saya, not round Rubirium. Write each change that would reach Rubirium into
  `docs/upgrading.md`, in the commit that makes it: what changed, what a project does to follow,
  and where Rubirium would feel it. Rubirium's repository isn't edited: adapting it is a separate
  effort.
- When a checkpoint is built or a decision changes, edit the plan and commit it. A checkpoint is
  done only by the user's word.

The user comments on the plan in its published copy, an artifact private to them:
https://claude.ai/artifact/G7kBtbzP3NmNA1atTDNoE7 (slug `7a6a286d-5bdf-4053-b150-d277a3ff3af8`).
The file here is the source: after a change to it, publish it there again, so what they comment on
is what the repository holds. Read a comment they send with the artifact's tools, and answer it
there.

## What projects wished for

`docs/wishlists.md`: what projects built on saya (soccer-sim, sandcastle-sim) wrote down for it,
each entry checked against saya's code and taken, left for a plan, left out with the reason, or
given a line in the guide. Keep each entry's status there as the work lands. Neither project's
repository is edited from here.

## The loop: saya-run

What an app answers (`App`), the driver (a lost device starts the app again from what it carries
over) and three runners, a feature each: the window's (`window`, or `headless` without winit), the
C interface's (`c`) and the page's (`web`, with its script half `@saya/run` in `saya-run/web/`,
which also holds the WebGPU fill, `@saya/run/fill`). A change to it is checked in every runner it
touches: `cargo test -p saya-run --all-features` (a small app on lavapipe, lost on purpose), the
example's window (`pnpm example --check`), its page (`pnpm test:example`, the lost-device test
included), its C interface (`cargo test -p saya-example --test interface`), and on the Mac
`pnpm check:ios`. A change that Rubirium's hosts would feel is checked there too, once it takes
the release.

## The tools: @saya/tools

The page's build and its wasm-bindgen check, `saya serve` (`pnpm example:web` is
`saya serve saya-example`), the stills' plumbing, `saya new` and `saya ios`. Like `@saya/run` it's
plain JavaScript with hand-kept declarations (`*.d.ts`): keep each in step with its module (the
package's type check runs its tests against them), and log through a `log` option, never the
console, outside `cli.js`.

- `saya new` copies the example as it stands, renamed, so a change to the example reaches every
  new project: `tests/example/template.spec.ts` (in `pnpm test:example`) holds that a made project
  carries none of the example's names, passes its crate's tests and draws the example's opening
  still. Its few edits that aren't renames (`projectEdits` in `saya-tools/new.js`) fail when the
  example's text moves: follow the example there. A file the example gains that a project
  shouldn't take goes in `new.js`'s `SKIPPED`.
- A project is made on this checkout's release tag by default, and on the checkout by path with
  `--local`. saya's own tests (the template test, the guide's test, `pnpm check:ios`) make theirs
  `local`, so they test saya as it stands.
- `saya new` reads `Cargo.toml` a line at a time: keep each dependency on one line (a test fails
  otherwise). oxfmt leaves TOML alone for this reason.

## The guide

`saya-guide/`. A change to saya's API or to how a project works updates the page that describes
it, and a change to the example keeps the walk-throughs (`8-a-second-example.md`,
`9-a-walked-yard.md`) quoting code a made project has: `saya-tools/test/guide.test.ts` and
`guide-yard.test.ts` fail when a step's "find" block no longer matches, the second also when the
walk's shader code it quotes changes. Shader tests use saya-wgsl's `ShaderSuite` and `assert_same_layout!`; a crate's build
script is `saya_wgsl::join::build(SHADERS, &[])`.

## Releases

A release is a tag, `v<version>`, of the one version the crates (`Cargo.toml`'s
`[workspace.package]`) and both packages share; `@saya/tools` names `@saya/run` by the same tag
(`saya-tools/test/version.test.ts` holds all of it). Projects, Rubirium among them, depend on a
tag. Never move a tag that's been pushed: a fix is the next version. wgpu is pinned exactly, and an
upgrade is a release of its own (`docs/upgrading-wgpu.md`).

## The iOS app

The example's iOS app (`saya-example/ios/`) is kept by hand: Swift files in its two folders
(synchronized groups), settings in `Config/SayaExample.xcconfig`, never `Config/Local.xcconfig`
(a person's signing). Keep `ios/include/saya_example.h` and `src/ios.rs` in step:
`tests/interface.rs` fails if they differ. The walk's (`saya-walk/ios/`, `SayaWalk`) is kept the
same way, its header `saya_walk.h`, whose pad numbers its interface test also holds to saya-run's.

## The browser suite

- `pnpm test:example` and `pnpm test:walk` draw on WebGPU on SwiftShader, Chromium's software GPU,
  asked for by flag and checked, so a still comes out the same on any machine of an OS. Keep them
  there. On Linux the compositor is on SwiftShader's Vulkan too (`softwareGpuArgs`), so a live page
  keeps its device; composited in software it lost it at every frame shown.
- `SAYA_STILLS_EXACT=1` holds every still to the byte: the check for a change meant to draw
  nothing. Each has its own config and port (`tests/playwright.config.ts`, `tests/walk.config.ts`).
- Run it in the background, and don't edit source files while it runs: `saya serve` builds what's
  on disk, and the template test copies the example as it stands.
- A failed still leaves its expected, actual and diff images in `tests/test-results/`.

## Assets

A project's own files are in its `assets/` and read by name (`saya_run::files::read`): beside a
window's binary or the crate's folder under cargo, fetched beside a page (`saya serve` mounts it,
`saya build` copies it to `web/assets/`), copied into the iOS app's bundle
(`ios/Config/copy-assets.sh`). The walk's pictures are drawn by `saya-walk/assets/pictures.py`.

Whenever an asset is needed (an image, a texture, a 3D object): look for a free resource first, on
any site whose licence allows it (CC0 libraries such as Poly Haven and ambientCG), or generate it by
code, as the example's boulder is (`saya-example/assets/boulder.py`, a uv script). If you can't
find the right image, give the user an image prompt; if you can't find the right 3D asset, make one
with the Blender tool.
