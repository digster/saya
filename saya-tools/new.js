// @saya/tools/new: a new saya project, made from saya's example (graphics library plan,
// checkpoint 6, decision T3).
//
// `saya new ../orbit` copies the example as it stands (its crate, shaders, assets, tests, page and
// iOS app) and renames it: every spelling of the example's name, in the files and their paths,
// becomes the project's. There's no template copy of the example to fall behind it: what a
// project starts as is whatever the example is today, which its own tests already hold. The few
// files the example doesn't have (the project's scripts, its stills' config, a README) are this
// package's `template/`.
//
// The crate becomes a workspace of its own: its manifest takes the workspace's package fields and
// dependency specs written in, and the workspace's release profile. saya's crates come from
// saya's repository at this checkout's release tag (`{ git = "…", tag = "v0.1.0" }`), and its
// tools from the same tag (graphics library plan, checkpoint 8); `--local` reaches this checkout
// by path instead, for working on saya itself (decision T4's way, as saya's own tests make one).
// The lockfile is the workspace's, so a project starts on the versions saya is tested with.
//
// The edits that aren't renames (where the iOS app finds the workspace, the README) are exact
// replacements that fail if the example's text has moved, so a change to the example that the
// template must follow shows up as a failing test, not as a broken project.

import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { basename, dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
/** This checkout of saya: its workspace, its example and these tools. */
export const SAYA_DIR = resolve(HERE, "..");
export const EXAMPLE_DIR = join(SAYA_DIR, "saya-example");
/** The project's own files the example doesn't have. */
export const TEMPLATE_DIR = join(HERE, "template");

/**
 * Any spelling of the example's name left in a project's text (a binary's metadata aside),
 * and the lower-case ones a person would see in a made project: a window's title, a log line's
 * target, a page's message, a command that's the example's own.
 */
export const LEFTOVER =
  /saya[-_ ]example|saya's example|SAYA_EXAMPLE|SayaExample|(?<![A-Za-z])Example|saya · example|target: "example"|The example can't|pnpm example/;

/** Names a crate can't take: Rust's own crates and keywords, and what the example depends on. */
const RESERVED = new Set(
  [
    "std core alloc test proc-macro build main self super crate",
    "async await dyn fn impl mod move mut pub ref static",
    "struct trait type unsafe use where while loop match enum",
    "wgpu glam bytemuck tracing pollster toml naga wesl winit",
    "wasm-bindgen js-sys web-sys objc2",
  ]
    .join(" ")
    .split(" "),
);

/** The name's spellings: the crate's (`my-orbit`), Rust's and C's (`my_orbit`), Swift's types' (`MyOrbit`). */
export function namesFor(name) {
  const words = name.split("-");
  return {
    kebab: name,
    snake: words.join("_"),
    upper: words.join("_").toUpperCase(),
    pascal: words.map((word) => word[0].toUpperCase() + word.slice(1)).join(""),
  };
}

/** SwiftUI's types a project's app names unqualified (`struct …App: App`, `some View`). */
const SWIFTUI = ["App", "View", "Scene", "Text", "Color", "Image", "Button", "State", "Group"];

/**
 * The capitalised identifiers in the example's Rust and Swift, with SwiftUI's: a project whose
 * type name is one of them (`app` as `App`, `impl App for App`) wouldn't build.
 */
export function namesInUse(exampleDir = EXAMPLE_DIR) {
  const used = new Set(SWIFTUI);
  for (const rel of exampleFiles(exampleDir)) {
    if (!rel.endsWith(".rs") && !rel.endsWith(".swift")) continue;
    const text = readFileSync(join(exampleDir, rel), "utf8").replace(/Example\w*/g, "");
    for (const [word] of text.matchAll(/\b[A-Z][A-Za-z0-9]*\b/g)) used.add(word);
  }
  return used;
}

/** Throws, saying why, unless `name` can name a project. */
export function checkName(name, exampleDir = EXAMPLE_DIR) {
  if (!/^[a-z][a-z0-9]*(-[a-z0-9]+)*$/.test(name)) {
    throw new Error(
      `"${name}" can't name a project: lowercase letters and digits, words joined by hyphens, a letter first (my-orbit)`,
    );
  }
  if (name === "saya" || name.startsWith("saya-")) {
    throw new Error(`"${name}" is saya's own: its crates are named saya-*`);
  }
  if (RESERVED.has(name))
    throw new Error(`"${name}" is a name Rust or the project's crates already use`);
  const { kebab, snake, upper, pascal } = namesFor(name);
  if ([kebab, snake, upper, pascal].some((form) => LEFTOVER.test(form) || /example/i.test(form))) {
    throw new Error(`"${name}" would read as the example's own name`);
  }
  if (namesInUse(exampleDir).has(pascal)) {
    throw new Error(
      `"${name}" would name its type ${pascal}, which the example's code or SwiftUI already names`,
    );
  }
}

/** `text` with every spelling of the example's name as the project's `names`. */
export function renameText(text, names) {
  return text
    .replaceAll("saya's example", names.kebab)
    .replaceAll("SAYA_EXAMPLE", names.upper)
    .replaceAll("SayaExample", names.pascal)
    .replaceAll("saya-example", names.kebab)
    .replaceAll("saya_example", names.snake)
    .replaceAll("saya example", names.kebab)
    .replaceAll("WebExample", `Web${names.pascal}`)
    .replace(/(?<![A-Za-z])Example/g, names.pascal);
}

/** Folders and files of the example a project doesn't take. */
const SKIPPED = new Set([
  "target",
  "pkg",
  "README.md",
  "xcuserdata",
  ".DS_Store",
  "Local.xcconfig",
]);

/** The files under `dir` (the example's a project takes), relative to it, in a stable order. */
export function exampleFiles(dir = EXAMPLE_DIR, skipped = SKIPPED) {
  const files = [];
  const walk = (rel) => {
    for (const entry of readdirSync(join(dir, rel), { withFileTypes: true })) {
      if (skipped.has(entry.name) || entry.name.endsWith(".xcworkspace")) continue;
      const path = rel ? join(rel, entry.name) : entry.name;
      if (entry.isDirectory()) walk(path);
      else files.push(path);
    }
  };
  walk("");
  return files.toSorted();
}

/** Whether `bytes` read as text (no NUL in their first 8 KB): a binary is copied as it is. */
function isText(bytes) {
  return !bytes.subarray(0, 8192).includes(0);
}

// ----- The manifest -----

/** A section's `key = value` lines from a TOML text, as a map (inline tables kept as text). */
export function sectionEntries(toml, section) {
  const entries = new Map();
  let inside = false;
  for (const raw of toml.split("\n")) {
    const line = raw.trim();
    if (line.startsWith("[")) {
      inside = line === `[${section}]`;
      continue;
    }
    if (!inside || line === "" || line.startsWith("#")) continue;
    const match = /^([A-Za-z0-9_-]+)\s*=\s*(.*?)\s*(#.*)?$/.exec(line);
    if (match) entries.set(match[1], match[2]);
  }
  return entries;
}

/** An inline table's or a version string's entries, in order: `{ a = "x", b = ["y"] }`. */
export function parseSpec(spec) {
  const text = spec.trim();
  if (text.startsWith('"')) return [["version", text]];
  if (!text.startsWith("{") || !text.endsWith("}")) throw new Error(`can't read the spec ${spec}`);
  const entries = [];
  let depth = 0;
  let start = 1;
  const body = text.slice(0, -1);
  for (let i = 1; i <= body.length; i++) {
    const c = body[i];
    if (c === "[") depth++;
    else if (c === "]") depth--;
    else if ((c === "," && depth === 0) || i === body.length) {
      const part = body.slice(start, i).trim();
      if (part) {
        const eq = part.indexOf("=");
        entries.push([part.slice(0, eq).trim(), part.slice(eq + 1).trim()]);
      }
      start = i + 1;
    }
  }
  return entries;
}

/** An array of strings' items, from its TOML text. */
function arrayItems(value) {
  return [...value.matchAll(/"([^"]*)"/g)].map((m) => m[1]);
}

/** `entries` as a spec: a bare version string where that's all there is, else an inline table. */
export function writeSpec(entries) {
  if (entries.length === 1 && entries[0][0] === "version") return entries[0][1];
  return `{ ${entries.map(([key, value]) => `${key} = ${value}`).join(", ")} }`;
}

/**
 * A member's dependency (`local`, its entries, with `workspace = true`) as the workspace's spec
 * (`shared`) written in: its features added to the workspace's, `optional` kept, and one of
 * saya's crates (a `path` in the workspace) from `saya`: by path from the project to a checkout
 * (a string), or from a repository at a tag (`{ git, tag }`).
 */
export function inheritSpec(shared, local, saya) {
  const entries = parseSpec(shared).flatMap(([key, value]) => {
    if (key !== "path") return [[key, value]];
    if (typeof saya === "string") return [[key, JSON.stringify(`${saya}/${JSON.parse(value)}`)]];
    return [
      ["git", JSON.stringify(saya.git)],
      ["tag", JSON.stringify(saya.tag)],
    ];
  });
  for (const [key, value] of local) {
    if (key === "workspace") continue;
    if (key === "features") {
      const at = entries.findIndex(([k]) => k === "features");
      const features = [
        ...new Set([...(at >= 0 ? arrayItems(entries[at][1]) : []), ...arrayItems(value)]),
      ];
      const written = `[${features.map((f) => JSON.stringify(f)).join(", ")}]`;
      if (at >= 0) entries[at] = ["features", written];
      else entries.push(["features", written]);
    } else entries.push([key, value]);
  }
  return writeSpec(entries);
}

/**
 * The project's Cargo.toml: the example's (`exampleToml`) with what it inherits from the workspace
 * (`workspaceToml`) written in, saya's crates from `saya` (see {@link inheritSpec}), its own
 * description, and a workspace of its own with the workspace's release profile.
 */
export function manifestFor(exampleToml, workspaceToml, saya, names) {
  const packageFields = sectionEntries(workspaceToml, "workspace.package");
  // Where saya lives is saya's, not the project's.
  packageFields.delete("repository");
  const shared = sectionEntries(workspaceToml, "workspace.dependencies");
  const spec = (name) => {
    const found = shared.get(name);
    if (found === undefined) throw new Error(`the workspace has no dependency ${name} to inherit`);
    return found;
  };
  const lines = exampleToml.split("\n").map((line) => {
    const field = /^([a-z-]+)\.workspace = true$/.exec(line);
    if (field) {
      const value = packageFields.get(field[1]);
      if (value !== undefined) return `${field[1]} = ${value}`;
      return `${field[1]} = ${inheritSpec(spec(field[1]), [], saya)}`;
    }
    const table = /^([a-z0-9-]+) = (\{.*workspace = true.*\})\s*(#.*)?$/.exec(line);
    if (table) return `${table[1]} = ${inheritSpec(spec(table[1]), parseSpec(table[2]), saya)}`;
    if (line.startsWith("description = ")) {
      return `description = ${JSON.stringify(`${names.kebab}: a saya project.`)}`;
    }
    return line;
  });
  // The workspace's release profile, without its own reasons for it.
  const release = [...sectionEntries(workspaceToml, "profile.release")]
    .map(([key, value]) => `${key} = ${value}`)
    .join("\n");
  return renameText(
    `${lines.join("\n").trimEnd()}\n\n` +
      "# Its own workspace, so cargo doesn't look for one above it.\n[workspace]\n" +
      (release
        ? "\n# The page's module, smaller and faster for some compile time, as saya's are built.\n" +
          `[profile.release]\n${release}\n`
        : ""),
    names,
  );
}

/**
 * How the project at `from` reaches saya's folder `to`: relative where they share a folder below
 * the file system's root (a project beside the checkout), else absolute (one in /tmp).
 */
export function pathTo(from, to) {
  const [fromTop] = resolve(from).split(sep).filter(Boolean);
  const [toTop] = resolve(to).split(sep).filter(Boolean);
  return (fromTop === toTop ? relative(from, to) : resolve(to)).split(sep).join("/");
}

// ----- The release a project depends on -----

/**
 * This checkout's release: its version (the workspace's, which the packages share), the tag a
 * project depends on (`v<version>`), and the repository saya lives in (the workspace's
 * `repository`).
 */
export function sayaRelease(sayaDir = SAYA_DIR) {
  const fields = sectionEntries(
    readFileSync(join(sayaDir, "Cargo.toml"), "utf8"),
    "workspace.package",
  );
  const version = fields.get("version");
  const repository = fields.get("repository");
  if (version === undefined || repository === undefined) {
    throw new Error(`${sayaDir}/Cargo.toml has no [workspace.package] version and repository`);
  }
  const plain = JSON.parse(version);
  return { version: plain, tag: `v${plain}`, repository: JSON.parse(repository) };
}

/**
 * How a project's package.json names one of saya's packages (`dir`, its folder in the repository)
 * at `release`: GitHub's shorthand for a repository there (pnpm fetches the tag's tarball), plain
 * git elsewhere. Either way the package comes from its folder (`&path:`).
 */
export function packageSpec(release, dir) {
  const github = /^https:\/\/github\.com\/([^/]+\/[^/]+?)(?:\.git)?\/?$/.exec(release.repository);
  const from = github ? `github:${github[1]}` : `git+${release.repository}`;
  return `${from}#${release.tag}&path:/${dir}`;
}

/**
 * The tags the checkout at `dir` is at (`git tag --points-at HEAD`), or undefined where it isn't
 * a git checkout. A project made from a checkout past its tag copies an example newer than the
 * crates it depends on.
 */
export function tagsAt(dir) {
  const result = spawnSync("git", ["-C", dir, "tag", "--points-at", "HEAD"], { encoding: "utf8" });
  if (result.error || result.status !== 0) return undefined;
  return result.stdout
    .split("\n")
    .map((tag) => tag.trim())
    .filter(Boolean);
}

/**
 * What a project made from this checkout copies or builds on, as paths in saya's repository: the
 * example, each saya crate its manifest names, and the tools (whose template it copies).
 */
export function releasePaths(exampleDir = EXAMPLE_DIR, sayaDir = SAYA_DIR) {
  const manifest = readFileSync(join(exampleDir, "Cargo.toml"), "utf8");
  const crates = new Set([...manifest.matchAll(/^(saya-[a-z]+)[ .=]/gm)].map((m) => m[1]));
  return [relative(sayaDir, exampleDir), ...[...crates].toSorted(), "saya-tools"];
}

/**
 * The files under `paths` in the checkout at `dir` that differ from `tag` (changed since it,
 * committed or not, or new and not ignored), sorted; or undefined where git can't say (not a
 * checkout, or the tag not fetched: a shallow clone has none). soccer-sim checked this by hand
 * when `saya new` warned that its checkout was past its tag.
 */
export function differingFrom(dir, tag, paths) {
  const git = (...args) => spawnSync("git", ["-C", dir, ...args], { encoding: "utf8" });
  const changed = git("diff", "--name-only", tag, "--", ...paths);
  const added = git("ls-files", "--others", "--exclude-standard", "--", ...paths);
  if (changed.error || changed.status !== 0 || added.error || added.status !== 0) return undefined;
  const files = new Set(
    `${changed.stdout}\n${added.stdout}`
      .split("\n")
      .map((line) => line.trim())
      .filter(Boolean),
  );
  return [...files].toSorted();
}

/** How many differing files {@link pastTagNote} names before it says how many more. */
const NAMED_FILES = 8;

/**
 * What `saya new` says of a project `made` from a checkout that isn't at its release's tag, or
 * undefined for one that is (or `local`, or where it can't tell). A warning naming the files that
 * differ, when some do; a plain note when none of what the project copies or builds on does.
 */
export function pastTagNote(made) {
  if (made.atRelease !== false || made.release === undefined) return undefined;
  const tag = made.release.tag;
  const remedy = `Make it from a checkout at the tag (git checkout ${tag}), or with --local to build on this one.`;
  if (made.differing === undefined) {
    return {
      level: "warn",
      text: `this checkout isn't at ${tag}: the project copies its example, but builds on ${tag}'s crates. ${remedy}`,
    };
  }
  if (made.differing.length === 0) {
    return {
      level: "info",
      text: `this checkout is past ${tag}, but nothing the project copies or builds on differs from it.`,
    };
  }
  const named = made.differing.slice(0, NAMED_FILES).join(", ");
  const more = made.differing.length - NAMED_FILES;
  return {
    level: "warn",
    text:
      `this checkout isn't at ${tag}, and ${made.differing.length} file(s) the project copies or builds on differ from it: ` +
      `${named}${more > 0 ? `, and ${more} more` : ""}. The project builds on ${tag}'s crates. ${remedy}`,
  };
}

// ----- The edits that aren't renames -----

/**
 * Exact replacements in the example's files (its own paths and text, before renaming): where the iOS app finds the
 * workspace (the project's folder, one above `ios/`, not the example's two), and what it says of
 * itself. Each must find its text once, or `makeProject` fails.
 */
export function projectEdits(names) {
  return [
    {
      file: join("ios", "Config", "build-rust.sh"),
      from: 'CORE="$SRCROOT/../.."',
      to: 'CORE="$SRCROOT/.."',
    },
    {
      file: join("ios", "Config", "SayaExample.xcconfig"),
      from: "// The Rust workspace (saya's root), from this project's folder (saya-example/ios/).\nSAYA_CORE = $(SRCROOT)/../..",
      to: "// The Rust workspace: the project's folder, above this one (ios/).\nSAYA_CORE = $(SRCROOT)/..",
    },
    {
      file: join("ios", "Config", "SayaExample.xcconfig"),
      from: "// ----- The Rust library: saya-example, built by Config/build-rust.sh before each build -----",
      to: "// ----- The Rust library: the project's crate, built by Config/build-rust.sh before each build -----",
    },
    {
      file: join("ios", "Config", "SayaExample.xcconfig"),
      from: "SAYA_BUNDLE_ID = com.example.saya",
      to: `SAYA_BUNDLE_ID = com.example.${names.kebab}`,
    },
  ];
}

/** `text` with `edit` made, which must find its text exactly once. */
function applyEdit(text, edit) {
  const count = text.split(edit.from).length - 1;
  if (count !== 1) {
    throw new Error(
      `saya new: expected ${JSON.stringify(edit.from)} once in the example's ${edit.file}, found it ${count} times: the template must follow a change to the example`,
    );
  }
  return text.replace(edit.from, edit.to);
}

/** A template file's text with its placeholders filled (`{{kebab}}`, `{{tools}}`, …). */
export function fillTemplate(text, values) {
  return text.replace(/\{\{(\w+)\}\}/g, (whole, key) => {
    if (!(key in values))
      throw new Error(`the template names {{${key}}}, which saya new doesn't fill`);
    return values[key];
  });
}

/**
 * Trims the project's lockfile (the workspace's, copied) to its own graph, every version kept:
 * `cargo update --workspace` re-resolves only the project's own entry. From the registry's index
 * on this machine if it can, else online. Returns whether it did; a project with the whole
 * workspace's lockfile still builds, and cargo trims it then.
 */
export function trimLockfile(dir) {
  for (const offline of [["--offline"], []]) {
    const result = spawnSync(
      "cargo",
      ["update", "--workspace", "--manifest-path", join(dir, "Cargo.toml"), ...offline],
      { encoding: "utf8" },
    );
    if (!result.error && result.status === 0) return true;
  }
  return false;
}

/**
 * The project's rust-toolchain.toml: the `[toolchain]` table saya's own pins (`toolchain`, its
 * file's text), so a project builds with the Rust saya is built and tested with, and has its
 * targets (the page's wasm32, the iPhone's and the simulator's) wherever it's made. Without it a
 * project outside the checkout takes the machine's default, which may lack wasm32.
 */
export function toolchainFor(toolchain) {
  const table = /\[toolchain\][\s\S]*/.exec(toolchain)?.[0];
  if (!table) throw new Error("saya's rust-toolchain.toml has no [toolchain] table");
  return (
    "# The Rust this project builds with: the toolchain saya is built and tested with, and the\n" +
    "# targets it draws on (the page's wasm32, the iPhone's and the iOS simulator's). rustup reads\n" +
    "# this file from the working directory upward and installs what it names the first time.\n" +
    table.trimEnd() +
    "\n"
  );
}

/** The Playwright version the tools are tested with, which a project's stills install. */
function playwrightVersion() {
  const own = JSON.parse(readFileSync(join(HERE, "package.json"), "utf8"));
  return own.devDependencies["@playwright/test"];
}

/**
 * Makes a project named `name` (the folder's own name by default) in `dir`, which must not exist
 * or be empty: on saya's `release` (this checkout's, {@link sayaRelease}, unless given), or on
 * this checkout by path where `local`. Returns its names, the files written (relative to `dir`),
 * whether its lockfile was trimmed to its own graph (see {@link trimLockfile}), and, on a release,
 * whether this checkout is at its tag (undefined where it can't tell). Throws, writing nothing,
 * for a bad name or a folder in use; and after writing, if a spelling of the example's name is
 * left in a text file (which a change to the example would cause).
 */
export function makeProject({
  dir,
  name,
  local = false,
  release,
  exampleDir = EXAMPLE_DIR,
  sayaDir = SAYA_DIR,
}) {
  const target = resolve(dir);
  const projectName = name ?? basename(target);
  checkName(projectName, exampleDir);
  if (existsSync(target) && readdirSync(target).length > 0) {
    throw new Error(`${target} isn't empty: saya new makes a project in a new folder`);
  }
  const names = namesFor(projectName);
  const on = local ? undefined : (release ?? sayaRelease(sayaDir));
  const checkout = pathTo(target, sayaDir);
  // saya's crates and tools: from the release's tag, or from this checkout by path.
  const saya = on ? { git: on.repository, tag: on.tag } : checkout;
  const values = {
    ...names,
    tools: on ? packageSpec(on, "saya-tools") : `link:${checkout}/saya-tools`,
    saya: on
      ? `saya's repository (${on.repository}) at its tag \`${on.tag}\`: the \`tag\` of each saya crate in \`Cargo.toml\`, and \`@saya/tools\` in \`package.json\`. To move to another release, change the tag in both, with wgpu's version if saya's has moved (saya's \`docs/upgrading-wgpu.md\` says how)`
      : `the saya checkout at \`${checkout}\`, by path (\`saya new --local\`), so keep it where it is`,
    playwright: playwrightVersion(),
  };

  // Every file, renamed and in memory first, so a failure writes nothing. A script keeps its
  // mode (the iOS build's step is run, not read).
  const out = new Map();
  const modes = new Map();
  const files = exampleFiles(exampleDir);
  const edits = projectEdits(names);
  for (const edit of edits) {
    if (!files.includes(edit.file))
      throw new Error(`saya new: the example has no ${edit.file} to edit`);
  }
  for (const rel of files) {
    const bytes = readFileSync(join(exampleDir, rel));
    const path = renameText(rel, names);
    modes.set(path, statSync(join(exampleDir, rel)).mode & 0o777);
    if (rel === "Cargo.toml") {
      out.set(
        path,
        manifestFor(
          bytes.toString("utf8"),
          readFileSync(join(sayaDir, "Cargo.toml"), "utf8"),
          saya,
          names,
        ),
      );
    } else if (isText(bytes)) {
      const edited = edits
        .filter((edit) => edit.file === rel)
        .reduce((text, edit) => applyEdit(text, edit), bytes.toString("utf8"));
      out.set(path, renameText(edited, names));
    } else out.set(path, bytes);
  }
  out.set("Cargo.lock", readFileSync(join(sayaDir, "Cargo.lock")));
  const toolchain = join(sayaDir, "rust-toolchain.toml");
  if (existsSync(toolchain))
    out.set("rust-toolchain.toml", toolchainFor(readFileSync(toolchain, "utf8")));
  for (const rel of exampleFiles(TEMPLATE_DIR, new Set())) {
    const text = fillTemplate(readFileSync(join(TEMPLATE_DIR, rel), "utf8"), values);
    // npm won't publish a file named .gitignore, so the template keeps it as gitignore.
    out.set(rel === "gitignore" ? ".gitignore" : rel, text);
  }

  for (const [path, contents] of out) {
    if (typeof contents === "string" && LEFTOVER.test(contents)) {
      const line = contents.split("\n").find((l) => LEFTOVER.test(l));
      throw new Error(`saya new: the example's name is left in ${path}: ${line?.trim()}`);
    }
  }
  for (const [path, contents] of out) {
    const file = join(target, path);
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, contents, { mode: modes.get(path) ?? 0o644 });
  }
  const trimmed = trimLockfile(target);
  const tags = on ? tagsAt(sayaDir) : undefined;
  const atRelease = tags === undefined ? undefined : tags.includes(on.tag);
  return {
    dir: target,
    names,
    files: [...out.keys()].toSorted(),
    lockfileTrimmed: trimmed,
    release: on,
    atRelease,
    // Past the tag: what the project copies or builds on that the tag doesn't have.
    differing:
      atRelease === false
        ? differingFrom(sayaDir, on.tag, releasePaths(exampleDir, sayaDir))
        : undefined,
  };
}
