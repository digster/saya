// The guide's walked yard (saya-guide/9-a-walked-yard.md, the additions plan, checkpoint 11)
// quotes a made project's code, and the walk's: each step's "find" block is replaced by its "put
// in its place" block. Here a project is made and every edit applied from the page's own code
// blocks, renamed as `saya new` renames the template, each of which must find its text exactly
// once; the shader code it quotes from the walk must be the walk's. (The checkpoint followed the
// page once in an empty folder, building, testing and drawing the result; this keeps it
// followable without building.)

import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { makeProject, namesFor, renameText, SAYA_DIR } from "../new.js";

const PAGE = join(SAYA_DIR, "saya-guide", "9-a-walked-yard.md");
const WALK = join(SAYA_DIR, "saya-walk", "shaders");

/** A test that runs cargo: its first call on a cold machine can take longer than Vitest's 5 s. */
const CARGO_TIMEOUT = 60_000;

const made: string[] = [];
afterEach(() => {
  for (const dir of made.splice(0)) rmSync(dir, { recursive: true, force: true });
});

/** The page's Rust and WGSL code blocks, in order. */
function codeBlocks(): string[] {
  return [...readFileSync(PAGE, "utf8").matchAll(/```(?:rust|wgsl)\n([\s\S]*?)```/g)].map(
    (m) => m[1]!,
  );
}

/** `text`'s lines that are code: no comments, no blank lines, each trimmed. */
function codeLines(text: string): string[] {
  return text
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line !== "" && !line.startsWith("//"));
}

/** Whether `quoted`'s code lines run, in order and unbroken, through `source`'s. */
function quotes(source: string, quoted: string): boolean {
  const [inner, outer] = [codeLines(quoted), codeLines(source)];
  return outer.some((_, at) => inner.every((line, k) => outer[at + k] === line));
}

/** The find and put-in-its-place pairs, by block, and the file each changes. */
const EDITS: readonly (readonly [string, number, number])[] = [
  // Step 2: walk it.
  ["src/app.rs", 0, 1],
  ["src/app.rs", 2, 3],
  ["src/look.rs", 4, 5],
  ["src/lib.rs", 6, 7],
  ["src/lib.rs", 8, 9],
  ["src/lib.rs", 10, 11],
  ["src/lib.rs", 12, 13],
  ["src/lib.rs", 14, 15],
  // Step 3: a hundred boulders.
  ["shaders/scene.wesl", 16, 17],
  ["shaders/scene.wesl", 18, 19],
  ["shaders/shadow.wesl", 20, 21],
  ["shaders/shadow.wesl", 22, 23],
  ["src/look.rs", 24, 25],
  ["src/lib.rs", 26, 27],
  ["src/lib.rs", 28, 29],
  ["src/lib.rs", 30, 31],
  ["src/lib.rs", 32, 33],
  ["src/lib.rs", 34, 35],
  ["src/lib.rs", 36, 37],
  ["src/lib.rs", 38, 39],
  // Step 4: gravel underfoot.
  ["src/look.rs", 40, 41],
  ["src/scene.rs", 42, 43],
  ["shaders/scene.wesl", 44, 45],
  ["src/lib.rs", 46, 47],
  ["src/lib.rs", 48, 49],
  ["src/lib.rs", 50, 51],
  ["src/lib.rs", 52, 53],
  ["src/lib.rs", 54, 55],
  ["src/lib.rs", 56, 57],
  ["src/lib.rs", 58, 59],
  ["src/lib.rs", 60, 61],
];

/** Makes a project and applies the page to it; returns its folder and what wasn't found once. */
function followThePage(root: string): { dir: string; missing: string[] } {
  const names = namesFor("yard");
  const blocks = codeBlocks().map((block) => renameText(block, names));
  const dir = makeProject({ dir: join(root, "yard"), local: true }).dir;
  const missing: string[] = [];
  for (const [file, from, to] of EDITS) {
    const path = join(dir, file);
    const text = readFileSync(path, "utf8");
    const count = text.split(blocks[from]!).length - 1;
    if (count !== 1)
      missing.push(`${file}: ${count} of ${JSON.stringify(blocks[from]!.slice(0, 60))}`);
    else writeFileSync(path, text.replace(blocks[from]!, blocks[to]!));
  }
  // Step 4's one edit in prose: saya-assets' line takes the images feature.
  const manifest = join(dir, "Cargo.toml");
  const toml = readFileSync(manifest, "utf8");
  const line = /^saya-assets = \{ (.*) \}$/m;
  if (!line.test(toml)) missing.push("Cargo.toml: no saya-assets line");
  else writeFileSync(manifest, toml.replace(line, 'saya-assets = { $1, features = ["images"] }'));
  return { dir, missing };
}

describe("the guide's walked yard", () => {
  it("has a code block for every find and every change, in order", () => {
    expect(codeBlocks()).toHaveLength(62);
    expect(readFileSync(PAGE, "utf8")).toContain('`, features = ["images"]`');
  });

  it(
    "finds every text it changes in a made project, once",
    () => {
      const root = mkdtempSync(join(tmpdir(), "saya-guide-yard-"));
      made.push(root);
      const { dir, missing } = followThePage(root);
      expect(missing).toEqual([]);
      // What the page added is there, and the floor it took out is gone from the scene's list.
      expect(readFileSync(join(dir, "src", "lib.rs"), "utf8")).toContain("fn walk_key(");
      expect(readFileSync(join(dir, "src", "scene.rs"), "utf8")).not.toContain(
        "out.extend(floor_vertices());",
      );
    },
    CARGO_TIMEOUT,
  );

  it("quotes the walk's own shader code", () => {
    const blocks = codeBlocks();
    const scene = readFileSync(join(WALK, "scene.wesl"), "utf8");
    const shadow = readFileSync(join(WALK, "shadow.wesl"), "utf8");
    // The copies' import, their vertex and vertex shader (before the template's own `fs`), and
    // the shadow pass's import and vertex shader (after the template's own `vs`).
    expect(quotes(scene, blocks[17]!.split("\n")[1]!)).toBe(true);
    expect(quotes(scene, blocks[19]!.split("@fragment")[0]!)).toBe(true);
    expect(quotes(shadow, blocks[21]!.split("\n")[0]!)).toBe(true);
    expect(quotes(shadow, blocks[23]!.split("}\n\n")[1]!)).toBe(true);
    // And the check would see a change: a line the walk hasn't, isn't quoted.
    expect(quotes(scene, "fn things_vs(vertex: MeshIn) -> VertexOut {")).toBe(false);
  });
});
