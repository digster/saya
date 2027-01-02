# Prompts

The prompts that shaped saya since it has had a repository of its own. Those before (its plan, its
eight checkpoints) are in Rubirium's PROMPT.md, numbered there; the numbers here follow them.

## 381. 2026-11-29

i will check later, you can mark it done for now. i have also created https://github.com/digster/saya and gave you access to it. Will that work for you?

(Answers to the questions that followed: public is fine; one fresh commit, not Rubirium's history; push saya's first commit straight to `main` and tag it `v0.1.0`; build checkpoint 8 now, without a plan of its own first.)

## 393. 2026-11-30

(Asked in Rubirium.) Now work on a change where we change the cursor pointer to a hand for deployments on devices wherever a cursor pointer is involved.

(Answers to the questions that followed: the iPad with a pointer and the Mac window; over the cube and the app's buttons, and on iPadOS a hand the whole time if feasible. The Mac window's half needs saya: an app couldn't set the window's cursor.)

## 394. 2026-11-30

(Asked in Rubirium, to "Push saya 0.2.0: fast-forward main to cursor, tag v0.2.0, push both?") Yes, push it

## 395. 2026-12-07

I want to create a low-poly 3d game. Let me know if the tools in the repo are good enough to use to create one, and if not, what things are missing.

## 396. 2026-12-08

* Considering saya as a graphics library, what missing pieces would you suggest to add(you have already suggested a few good additions above, would be nice to consolidate again with any other missing things)?
* Considering another set of suggestions for an engine-lite sort of library, what would be some good additions?
* saya's proposition is of a graphics library first, not a game engine, but we are also exploring to sort of make it a game engine-lite sort of library that is good enough to make  low poly/simple sort of 3D games. I would expect a lot of the other mature libs to do the heavy lifting for the other bits and pieces. saya's main draw is that it works cross-platform on web and mobile. 
* Also, let me know if any of the new things would break [Rubyrium](https://github.com/digster/rubirium).

## 397. 2026-12-08

create a plan for the graphics library suggestions; add the engine-lite suggestions to the plan's for future consideration section.

## 398. 2026-12-08

Before I review the plan, make a few changes in it -

* Instead of making all the changes considering rubirium, let's just note all the changes that are done and might affect rubirium which can be used in a separate effort where we'll adapt rubirium for saya's new changes.
* Postpone the Android and Windows support for future.
* If it's not absolutely essential for me to check with my Mac at every checkpoint, keep working and I'll check everything at the end.

## 399. 2026-12-08

i cant comment on the plan.

## 400. 2026-12-08

(Six comments on the plan's published copy, each sent to Claude.)

- On A11's other way, "A CC0 pack throughout (Kenney's, Quaternius's)…": use this.
- On "This cloud environment's setup" in what I need from you: consider it already approved.
- On "SSGI and SSR" in other ideas: Evaluate this for the current plan.
- On "Compressed textures" in other ideas: Evaluate this for the current plan.
- On "Particles by the thousand, moved on the GPU" in other ideas: Evaluate this for the current plan.
- On A14's other way, "Upgrade first, so the new code is written once, against 31": use this.

## 401. 2026-12-08

(A comment in the same thread on "Particles by the thousand, moved on the GPU", in answer to my weighing it and leaving it out.)

no, let's move it to the gpu.

## 402. 2026-12-08

(A comment in the same thread, after particles moved on the GPU had been planned as a checkpoint.)

Actually, on reconsideration, let's go with your original decision and keep it out.

## 403. 2026-12-08

(A comment in the same thread, on the offer of a few thousand leaves placed on the CPU.)

ok, i will take the smaller offer.

## 404. 2026-12-08

Start working on the plan.

## 405. 2026-12-08

(Eight screenshots attached: `pnpm check:ios` failing at both tips of the branch, then the walk's
frame times on the Mac, in the order asked.)

I have attached all the screenshots in order except the ones for mobile, which we will do on a local session when I connect my device(when we are done doing the changes in this session), so that it's easier.
There are errors for pnpm check:ios for both the tips of the branches. The game screenshots are in order in which they were asked. The higher ms are mostly for fullscreen, traa being higher than normal and the safari one the highest.

## 406. 2026-12-08

(Two screenshots, no words: `pnpm check:ios`'s summaries after the first simulator fix.)

## 407. 2026-12-08

pnpm check:mac was fine

## 408. 2026-12-08

The tests pass now.

## 409. 2026-12-08

(Asked: tag commit `ae04856` as `v0.3.0`, push the tag to GitHub, and fast-forward `main` to it?)

yes, tag and push it

## 410. 2026-12-08

tag pushed

## 411. 2026-12-08

My iPad is connected. Read the last session’s notes and continue the remainder of the plan.

## 412. 2026-12-08

signed in, account shows in Xcode

## 413. 2026-12-08

trusted it, iPad is unlocked

## 414. 2026-12-08

No controller

## 415. 2026-12-08

I have attached the Safari screenshots in the order they were asked for. The walk timeline is in the downloads. For ipad, walking is usually 16.7 ms and about 200 frames and while rotating the camera it depends on the scene and how fast it moves, it's again 16.7 ms and between 100 to 250 frames.

## 416. 2026-12-08

Yes, tag and push

## 417. 2026-12-08

Yes, they're done

## 418. 2026-12-08

(Given by the checkpoint 12 session, as a session of its own on a branch of v0.4.0.)

Two of the walk's page tests in `tests/walk/page.spec.ts` fail on a Mac and pass in the Linux container: "a held key walks the walker ahead, and its release stops them" (around line 70) and "walks by a key's place whatever it prints, as on a French keyboard" (around line 89). They hold a key for a wall-clock time (1000 ms, 600 ms) and then ask for a distance walked. The walk clamps its step to 0.25 s a frame (`frame` in `saya-walk/src/app.rs`). On the Mac, SwiftShader draws a frame more slowly than that, so the walker goes 0 to 0.6 m where the tests ask for more than 1 and more than 0.3. A press and release inside one frame can walk nothing at all.

Make these tests hold a key until enough frames have run, not for a fixed time. For example, poll `window.__SAYA__.walker()` with `expect.poll`, or wait on a frame count if the page exposes one (read `saya-walk/web/main.js`; if you add anything to `window.__SAYA__`, keep the walk's page code's style and comments). Keep what each test means:
- The walker goes ahead along where they faced.
- The release stops them: no movement over the next frames, measured in frames rather than milliseconds.
- On AZERTY, the key at Z's place walks nowhere over as many frames as the key at W's place walks. Make sure frames actually ran during the Z hold, so the "nowhere" isn't trivially true.

Done when both pass on the Mac (`pnpm test:walk page.spec.ts -g "held key walks|French keyboard"`) and the whole `pnpm test:walk page.spec.ts` still passes there except nothing new. The stills (`stills.spec.ts`) are recorded on Linux only, so don't run or re-record them on the Mac. Follow the repository's `CLAUDE.md` (the browser suite runs in the background, and no source files are edited while it runs), add the lesson to `LEARNINGS.md` (it has an entry on these two tests to update), and append the prompt to `PROMPT.md` and a summary to `memory/2026-12-08.md`. Commit on this branch; don't push.

## 419. 2026-12-08

merge it into main

## 420. 2026-12-08

Push main

## 421. 2026-12-08

(In the checkpoint 12 session, before 418.)

start the key-hold tests task

## 422. 2026-12-08

Yes, merge it

## 423. 2026-12-08

Since the work on this branch was done first, maintain the order and then push both.

## 424. 2026-12-08

Yes, squash them

## 425. 2026-12-18

Some recently worked on projects added a saya wishlist file. Go through them and see if there is anything worth incorporating in the repo. After your analysis, do not start the work and wait for my word.

* https://github.com/digster/soccer-sim/blob/main/docs/for-saya.md
* https://github.com/digster/sandcastle-sim/blob/main/docs/saya-wishes.md

## 426. 2026-12-18

First note this analysis that you have done somewhere. Work on the faults + additions + the live page on SwiftShader + guide only.

## 427. 2026-12-18

Prepare 0.5.0

## 428. 2026-12-19

create a handover note so that I can run this branch from my local so that you can check and do all these things yourself.

## 429. 2026-12-19

Read HANDOVER.md and do what it says: run the Mac's checks on this branch, and if they pass, tag and push v0.5.0 and fast-forward main.

## 430. 2026-12-19

Open and merge PR

## 431. 2026-12-28

(In sandcastle-sim's session, to "the two saya changes: the border fix and an option to hide the mouse arrow".) Work on everything one after the other.

## 432. 2027-01-02

(In soccer-sim's session, on its Toy Box plan: "what we don't have add to Saya or in the game.", then "Start building." and "Okay, keep working on them one after the other. I will check everything at the end.") An overlay's quad that turns, and a font that measures its words.
