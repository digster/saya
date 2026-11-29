// The guide's walk-through (saya-guide/8-a-second-example.md, graphics library plan,
// checkpoint 7) quotes a made project's code: each step's "find" block is replaced by its "put in
// its place" block. A change to the example would leave the page quoting code a project no longer
// has, so here a project is made and every edit applied from the page's own code blocks, each of
// which must find its text exactly once. (The checkpoint followed the page by hand once, building,
// testing and drawing the result; this keeps it followable without building.)

import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { makeProject, SAYA_DIR } from "../new.js";

const PAGE = join(SAYA_DIR, "saya-guide", "8-a-second-example.md");

/** A test that runs cargo: its first call on a cold machine can take longer than Vitest's 5 s. */
const CARGO_TIMEOUT = 60_000;

const made: string[] = [];
afterEach(() => {
  for (const dir of made.splice(0)) rmSync(dir, { recursive: true, force: true });
});

/** The page's Rust code blocks, in order. */
function rustBlocks(): string[] {
  return [...readFileSync(PAGE, "utf8").matchAll(/```rust\n([\s\S]*?)```/g)].map((m) => m[1]!);
}

describe("the guide's second example", () => {
  it(
    "finds every text it changes in a made project, once",
    () => {
      const blocks = rustBlocks();
      expect(blocks).toHaveLength(20);
      const root = mkdtempSync(join(tmpdir(), "saya-guide-"));
      made.push(root);
      const dir = makeProject({ dir: join(root, "garden"), local: true }).dir;
      const missing: string[] = [];
      const replace = (file: string, from: string, to: string) => {
        const path = join(dir, file);
        const text = readFileSync(path, "utf8");
        const count = text.split(from).length - 1;
        if (count !== 1) missing.push(`${file}: ${count} of ${JSON.stringify(from.slice(0, 50))}`);
        else writeFileSync(path, text.replace(from, to));
      };
      const b = blocks;
      // Step 2, the sun; step 3, the stones; step 4, the plinth; step 5, the fireflies.
      replace("src/look.rs", b[0]!, b[2]!);
      replace("src/look.rs", b[1]!, b[3]!);
      replace("src/look.rs", b[4]!, b[5]!);
      replace("src/scene.rs", b[6]!, b[7]!);
      replace("src/scene.rs", b[8]!, b[9]!);
      replace("src/look.rs", b[10]!, b[13]!);
      replace("src/look.rs", b[11]!, b[14]!);
      replace("src/look.rs", b[12]!, b[15]!);
      // Step 6, the checks: the window's check, and three places in the GPU tests.
      replace("src/app.rs", b[16]!, b[17]!);
      const gpu = readFileSync(join(dir, "tests", "gpu.rs"), "utf8");
      expect(gpu.split(b[18]!.trim()).length - 1).toBe(3);
      expect(missing).toEqual([]);
    },
    CARGO_TIMEOUT,
  );
});
