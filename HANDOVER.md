# Handover: release saya 0.5.0 from the user's Mac

Written 19 December 2026 by the cloud session that built and prepared 0.5.0, for a Claude Code
session running on the user's Mac. Read it whole before running anything. When the release is
done, this file and the line in `CLAUDE.md` that points at it are removed (the last step below).

## For the user: starting the session on your Mac

From your saya checkout (`~/lab/saya` in the README; use yours if it's elsewhere), each command in
turn:

```bash
cd ~/lab/saya
```

```bash
git fetch origin
```

```bash
git switch claude/quirky-bell-s1jl5q
```

```bash
git pull --ff-only
```

```bash
claude
```

Then give it this prompt:

> Read HANDOVER.md and do what it says: run the Mac's checks on this branch, and if they pass,
> tag and push v0.5.0 and fast-forward main.

## What's on this branch

- **`8d53652` "saya 0.5.0"**: the release commit. The crates' version (`Cargo.toml`'s
  `[workspace.package]`, and the lockfile's eight saya crates), both packages
  (`saya-run/web/package.json`, `saya-tools/package.json`) and `@saya/tools`'s spec for
  `@saya/run` are 0.5.0; the README has a `v0.5.0` row; `docs/upgrading.md`'s "From 0.4 to 0.5"
  says what a project does to follow (one change it builds against: `read_buffer`, now read after
  the submit).
- **What 0.5.0 holds** is what two projects on 0.4 wished for (`docs/wishlists.md`, each entry's
  status there): five faults fixed (`saya serve` watching every local crate, the glyph atlas
  starting over, a page's log in the console, `read_buffer`, grown buffers freed), small additions
  (compute pipelines and their timing, a read-back every frame, pose blends, a skinned copy's own
  numbers, `WindowApp::checking`, exact stills, `saya new` naming what differs from its tag, the
  page runner's trace, `assert_same_constants!`), a live page that keeps its device on SwiftShader
  on Linux, and the projects' lessons in the guide.
- **`cf5c825`**, just before it: the walk's pad and blur page tests hold over frames, not the
  clock (the pad's failed once under load in the cloud).
- After them, this handover's own commit (this file, a line in `CLAUDE.md`, the notes).

Today's notes are `memory/2026-12-18.md` and `memory/2026-12-19.md`; `LEARNINGS.md`'s
"Projects' wishes" section has what this work taught.

## What the cloud checked (Linux, lavapipe and SwiftShader)

All of `pnpm check` behind the release commit, with `SAYA_STILLS_EXACT=1`: formatting, lint
(clippy native and wasm32, oxlint), the type checks, every crate's tests on lavapipe (343 passed,
none skipped for want of a GPU), 104 unit tests, `pnpm test:example` 16 of 16 and
`pnpm test:walk` 24 of 24, every still byte for byte the same as before.

What it couldn't check, and is yours: Apple's Metal compiler and a real GPU (`pnpm check:mac`),
the iOS simulator (`pnpm check:ios`), and the page tests on the Mac's Chromium.

## The user's word

On 19 December, after being given the Mac's checks, the tag and `main`'s move as steps for them to
run, the user wrote: "create a handover note so that I can run this branch from my local so that
you can check and do all these things yourself." So this session runs the checks below, and only
if every one passes: tags `v0.5.0`, pushes the tag, and fast-forwards `main`. Anything else (a
failing check you'd fix by changing saya's code, a step that wants a person's hands) is reported to
the user before it's done.

## Before the steps

- Requirements (README, "Working on saya"): Rust through rustup (`rust-toolchain.toml` pins
  1.93.1 and its targets, installed on first use), the wasm-bindgen CLI 0.2.129
  (`cargo install wasm-bindgen-cli --version 0.2.129 --locked` if `wasm-bindgen --version` says
  otherwise), Node.js 24.11 or newer, pnpm 10, Xcode 27 with an iOS simulator.
- `git status` is clean, and `git log --oneline -3` shows this handover's commit over `8d53652`
  "saya 0.5.0" and `cf5c825`.
- Commits are the user's (`digster`, `3542726+digster@users.noreply.github.com`), with no
  co-author line. Each prompt goes into `PROMPT.md`, each piece of work into
  `memory/YYYY-MM-DD.md` for the day it's done (the user's global instructions say so too).

## The steps, in order

Run each from the repository's root. A step's run takes minutes; run the long ones in the
background and read their output when they finish.

1. The packages:

   ```bash
   pnpm install
   ```

2. Metal and the Mac's GPU. Two steps: the example's `--check` through Metal, then saya-run's and
   the example's GPU tests with `SAYA_REQUIRE_GPU=1`. Its summary must say both passed, and it
   exits 0. It also prints what's left for a person to look at (the window, Safari): say those to
   the user, don't try them.

   ```bash
   pnpm check:mac
   ```

3. The iOS simulator. Seven steps (the C interfaces' tests, the example's and the walk's
   `--check`, a capture against the Mac's, both apps' UI tests, a made project's UI test); every
   one must pass, and it exits 0. The first run builds for the simulator: many minutes.

   ```bash
   pnpm check:ios
   ```

4. The walk's page tests on the Mac's Chromium: 14 of 14. The pad's and the blur's tests changed in
   `cf5c825`; the two key tests that hold over frames passed on this Mac on 8 December.

   ```bash
   pnpm test:walk page.spec.ts
   ```

5. The example's page tests on the Mac's Chromium: 8 of 8, the new "logs to the console" among
   them.

   ```bash
   pnpm test:example page.spec.ts
   ```

Run only `page.spec.ts` in steps 4 and 5. The stills are Linux's alone (`SNAPSHOT_PATHS` keeps
them by platform): a still drawn on the Mac with none recorded for darwin writes one, under
`tests/example/screenshots/darwin/` or `tests/walk/screenshots/darwin/`. If one appears, delete it
and commit nothing of it.

## If a check fails

Don't tag. Read the output for the step's own error, and compare with `LEARNINGS.md` (the iOS
simulator's entries, "A walk test holds a key over frames", "On iOS, nothing that touches a layer
runs on a thread of its own"). Then tell the user what failed, the lines that say why, and what
you'd change, and wait for their word before changing saya's code. If they agree to a fix: a test
that reproduces it first, the fix, the Mac's step again, and the cloud's checks that the fix
touches (the command for each is in `CLAUDE.md`). The tag then goes on the commit that has the fix
(the closing commit below), not on `8d53652`.

On this Mac, SwiftShader composites in software (the new Vulkan compositor flags are Linux's
alone, `softwareGpuArgs` in `saya-tools/stills.js`), so a live page loses its device about once a
second and its early frames can stall for seconds. A page test that fails there by waiting on the
clock is the known shape: hold it over frames as `tests/walk/page.spec.ts`'s helpers do.

## When every check passes

1. Tag the release commit and push the tag. Never move a tag once pushed: a fix is the next
   version.

   ```bash
   git tag -a v0.5.0 -m "saya 0.5.0" 8d53652
   ```

   ```bash
   git push origin v0.5.0
   ```

   ```bash
   git ls-remote --tags origin v0.5.0
   ```

   The last must show `v0.5.0` and, as `v0.5.0^{}`, `8d53652…`.

2. Close the handover in one commit on the branch: delete `HANDOVER.md`, delete the "Handover"
   section from `CLAUDE.md`, add the prompt to `PROMPT.md`, and write what was run and what came of
   it (each check's result, the tag's object) into the day's `memory/` file. Then push the branch:

   ```bash
   git push origin claude/quirky-bell-s1jl5q
   ```

3. Fast-forward `main` to the branch (it's at `95bfc3a`, where the branch began, so this is a
   fast-forward; git refuses it otherwise, and then stop and tell the user):

   ```bash
   git push origin claude/quirky-bell-s1jl5q:main
   ```

   ```bash
   git ls-remote origin main v0.5.0
   ```

4. Tell the user: each check's result, the tag pushed at `8d53652`, `main` moved, and what
   `pnpm check:mac` left for a person to look at.

## Not to do

- Don't re-record a still, on the Mac or anywhere: nothing in 0.5.0 means to change one, and
  every still was held to the byte in the cloud.
- Don't edit Rubirium, soccer-sim or sandcastle-sim: they take 0.5.0 by their own efforts, from
  `docs/upgrading.md`.
- Don't push a tag other than `v0.5.0`, or push to `main` anything but the fast-forward above.
