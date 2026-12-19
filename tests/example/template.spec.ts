import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { expect, test } from "@playwright/test";
import { LEFTOVER, makeProject, type Made } from "@saya/tools/new";
import { readProject } from "@saya/tools/project";
import { serveProject } from "@saya/tools/serve";
import { assertSoftwareGpu, canvasRgba, expectStill, png } from "@saya/tools/stills";

/**
 * `saya new` (graphics library plan, checkpoint 6, step 4): a project made from saya's example, in
 * a folder of its own, carries none of the example's names, passes its own crate's tests, and its
 * page draws the example's opening view: its first still is the example's own `default` still
 * (stills.spec.ts), pixel for pixel within the stills' tolerance, since it's the same code renamed.
 *
 * The project is made on this checkout (`local`), so what's tested is saya as it stands, not its
 * last tag. cargo builds into saya's target folder (or `CARGO_TARGET_DIR`), so what the two
 * workspaces share isn't built twice (the crates the made project compiles with other features
 * are). Its GPU tests draw where there's an adapter: here, with `VK_ICD_FILENAMES` pointing at
 * lavapipe, as for the example's.
 */

const ROOT = resolve(import.meta.dirname, "..", "..");
/** cargo's builds: saya's, or wherever this machine keeps them. */
const TARGET = process.env["CARGO_TARGET_DIR"] ?? join(ROOT, "target");
const SIZE = { width: 960, height: 600 } as const;

test.describe.configure({ mode: "serial" });

let scratch: string;
let made: Made;
let targetBefore: string | undefined;

test.beforeAll(() => {
  scratch = mkdtempSync(join(tmpdir(), "saya-template-"));
  made = makeProject({ dir: join(scratch, "orbit"), local: true });
  targetBefore = process.env["CARGO_TARGET_DIR"];
  process.env["CARGO_TARGET_DIR"] = TARGET;
});

test.afterAll(() => {
  if (targetBefore === undefined) delete process.env["CARGO_TARGET_DIR"];
  else process.env["CARGO_TARGET_DIR"] = targetBefore;
  rmSync(scratch, { recursive: true, force: true });
});

test("a made project carries none of the example's names", () => {
  expect(made.names.kebab).toBe("orbit");
  expect(made.lockfileTrimmed).toBe(true);
  expect(made.files).toContain("rust-toolchain.toml");
  for (const file of made.files.filter((f) => !f.endsWith(".glb"))) {
    const text = readFileSync(join(made.dir, file), "utf8");
    const line = text.split("\n").find((l) => LEFTOVER.test(l));
    expect(line, `${file} still names the example`).toBeUndefined();
  }
});

test("a made project's crate passes its own tests", () => {
  // Its first build compiles what it doesn't share with saya's workspace: minutes.
  test.setTimeout(1_800_000);
  // From its own folder, so rustup takes its rust-toolchain.toml, as a person running it would.
  const result = spawnSync("cargo", ["test"], {
    cwd: made.dir,
    encoding: "utf8",
    env: process.env,
    maxBuffer: 256 * 1024 * 1024,
  });
  const tail = `${result.stdout}\n${result.stderr}`.split("\n").slice(-40).join("\n");
  expect(result.status, tail).toBe(0);
  expect(result.stdout).toMatch(/test result: ok/);
});

test("a made project's page draws the example's opening still", async ({ page }) => {
  test.setTimeout(1_800_000);
  // Its module built, its page served as it is on disk, on a port of its own.
  const server = await serveProject(readProject(made.dir), { port: 0, watch: false });
  try {
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(error.message));
    await page.goto(`http://127.0.0.1:${server.port}/?offscreen`);
    await assertSoftwareGpu(page);
    await page.waitForFunction(() => "__SAYA__" in window, null, { timeout: 100_000 });
    expect(errors).toEqual([]);
    const picture = png(await canvasRgba(page), SIZE.width, SIZE.height);
    // The example's own opening still: the project is the example, renamed.
    await expectStill(picture, "default.png");
  } finally {
    await server.close();
  }
});
