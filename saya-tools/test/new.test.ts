// @saya/tools/new: a project made from saya's example, renamed, with a manifest of its own. The
// whole build of a made project, its page and its first still are `tests/example/template.spec.ts`.

import { spawnSync } from "node:child_process";
import {
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import {
  checkName,
  EXAMPLE_DIR,
  exampleFiles,
  fillTemplate,
  inheritSpec,
  LEFTOVER,
  makeProject,
  manifestFor,
  namesFor,
  packageSpec,
  parseSpec,
  pathTo,
  renameText,
  SAYA_DIR,
  sayaRelease,
  sectionEntries,
  tagsAt,
  differingFrom,
  pastTagNote,
  releasePaths,
  writeSpec,
} from "../new.js";
import { readProject } from "../project.js";

/** A test that runs cargo: its first call on a cold machine can take longer than Vitest's 5 s. */
const CARGO_TIMEOUT = 60_000;

const made: string[] = [];
afterEach(() => {
  for (const dir of made.splice(0)) rmSync(dir, { recursive: true, force: true });
});

/** A rust-toolchain.toml's `[toolchain]` table. */
const pin = (text: string) => /\[toolchain\][\s\S]*/.exec(text)?.[0];

/** A new, empty scratch folder. */
function scratch(): string {
  const dir = mkdtempSync(join(tmpdir(), "saya-new-"));
  made.push(dir);
  return dir;
}

describe("a project's name", () => {
  it("is spelled as each language spells a name", () => {
    expect(namesFor("my-orbit")).toEqual({
      kebab: "my-orbit",
      snake: "my_orbit",
      upper: "MY_ORBIT",
      pascal: "MyOrbit",
    });
    expect(namesFor("orbit2").pascal).toBe("Orbit2");
  });

  it("is refused where it couldn't name a crate, or would read as saya's or the example's", () => {
    const accepted = ["Orbit", "my_orbit", "-orbit", "orbit-", "2orbit", "my--orbit", ""].filter(
      (bad) => {
        try {
          checkName(bad);
          return true;
        } catch (error) {
          return !/can't name a project/.test(String(error));
        }
      },
    );
    expect(accepted).toEqual([]);
    expect(() => checkName("saya")).toThrow(/saya's own/);
    expect(() => checkName("saya-orbit")).toThrow(/saya's own/);
    expect(() => checkName("wgpu")).toThrow(/already use/);
    expect(() => checkName("test")).toThrow(/already use/);
    expect(() => checkName("my-example")).toThrow(/example's own name/);
    // A type the example's code or SwiftUI already names: `impl App for App`, a module `View`.
    expect(() => checkName("app")).toThrow(/already names/);
    expect(() => checkName("view")).toThrow(/already names/);
    expect(() => checkName("scene")).toThrow(/already names/);
    expect(() => checkName("orbit")).not.toThrow();
  });
});

describe("renaming", () => {
  it("changes every spelling of the example's name, and leaves the word alone", () => {
    const names = namesFor("my-orbit");
    const text = [
      "saya's example in a page; the example's boulder",
      "saya-example, saya_example, SAYA_EXAMPLE_H, libsaya_example.a",
      "SayaExample.xcodeproj, import SayaExampleC, SayaExampleUITests",
      "struct Example; ExampleError; ExampleView; web_app!(WebExample, Example)",
      "generator: saya example boulder.py; an example of it",
    ].join("\n");
    const renamed = renameText(text, names);
    expect(renamed).toBe(
      [
        "my-orbit in a page; the example's boulder",
        "my-orbit, my_orbit, MY_ORBIT_H, libmy_orbit.a",
        "MyOrbit.xcodeproj, import MyOrbitC, MyOrbitUITests",
        "struct MyOrbit; MyOrbitError; MyOrbitView; web_app!(WebMyOrbit, MyOrbit)",
        "generator: my-orbit boulder.py; an example of it",
      ].join("\n"),
    );
    expect(LEFTOVER.test(renamed)).toBe(false);
    // What a person sees of the example's name in lower case counts too.
    const seen = [
      'const TITLE: &str = "saya · example";',
      'info!(target: "example", "ready")',
      "The example can't run here",
      "`pnpm example:web`",
    ];
    expect(seen.filter((shown) => !LEFTOVER.test(shown))).toEqual([]);
    expect(LEFTOVER.test(text)).toBe(true);
  });

  it("takes the example's files, never its build output, its README or a person's settings", () => {
    const files = exampleFiles();
    expect(files).toContain("Cargo.toml");
    expect(files).toContain(join("ios", "Config", "build-rust.sh"));
    expect(files.some((f) => f.startsWith(join("web", "pkg")))).toBe(false);
    expect(files).not.toContain("README.md");
    expect(files.some((f) => f.includes("xcuserdata") || f.endsWith("Local.xcconfig"))).toBe(false);
  });
});

describe("the manifest", () => {
  it("reads every dependency saya's workspace shares, each written on one line", () => {
    // saya new reads the workspace's manifest a line at a time: a spec split over lines (as a
    // formatter would split a long one) would be cut short in every project made from it.
    const toml = readFileSync(join(SAYA_DIR, "Cargo.toml"), "utf8");
    const shared = sectionEntries(toml, "workspace.dependencies");
    expect(shared.size).toBeGreaterThan(10);
    const unreadable = [...shared]
      .filter(([, spec]) => {
        try {
          parseSpec(spec);
          return false;
        } catch {
          return true;
        }
      })
      .map(([name]) => name);
    expect(unreadable).toEqual([]);
  });

  it("reads and writes a dependency's spec", () => {
    expect(parseSpec('"0.4.0"')).toEqual([["version", '"0.4.0"']]);
    expect(
      parseSpec('{ version = "=30.0.2", default-features = false, features = ["std", "wgsl"] }'),
    ).toEqual([
      ["version", '"=30.0.2"'],
      ["default-features", "false"],
      ["features", '["std", "wgsl"]'],
    ]);
    expect(writeSpec([["version", '"1"']])).toBe('"1"');
    expect(
      writeSpec([
        ["path", '"x"'],
        ["optional", "true"],
      ]),
    ).toBe('{ path = "x", optional = true }');
  });

  it("writes in what a member inherits: features added, saya's crates by path or by tag", () => {
    expect(
      inheritSpec(
        '{ path = "saya-run" }',
        [
          ["workspace", "true"],
          ["features", '["window", "c"]'],
        ],
        "../saya",
      ),
    ).toBe('{ path = "../saya/saya-run", features = ["window", "c"] }');
    const tag = { git: "https://github.com/digster/saya", tag: "v0.1.0" };
    expect(
      inheritSpec(
        '{ path = "saya-run" }',
        [
          ["workspace", "true"],
          ["features", '["web"]'],
        ],
        tag,
      ),
    ).toBe('{ git = "https://github.com/digster/saya", tag = "v0.1.0", features = ["web"] }');
    expect(
      inheritSpec(
        '{ version = "=30.0.2", features = ["std", "wgsl"] }',
        [
          ["workspace", "true"],
          ["features", '["wgsl", "metal"]'],
        ],
        tag,
      ),
    ).toBe('{ version = "=30.0.2", features = ["std", "wgsl", "metal"] }');
    expect(inheritSpec('"0.34.3"', [], "x")).toBe('"0.34.3"');
    expect(
      inheritSpec(
        '"0.3"',
        [
          ["workspace", "true"],
          ["optional", "true"],
        ],
        "x",
      ),
    ).toBe('{ version = "0.3", optional = true }');
  });

  it("is the example's, inheriting nothing, a workspace of its own", () => {
    const toml = manifestFor(
      readFileSync(join(EXAMPLE_DIR, "Cargo.toml"), "utf8"),
      readFileSync(join(SAYA_DIR, "Cargo.toml"), "utf8"),
      { git: "https://github.com/digster/saya", tag: "v0.1.0" },
      namesFor("orbit"),
    );
    expect(toml).toMatch(/^\[package\]\nname = "orbit"\n/);
    expect(toml).not.toContain("workspace = true");
    expect(toml).not.toMatch(/\.workspace/);
    expect(toml).toContain(
      'saya-gfx = { git = "https://github.com/digster/saya", tag = "v0.1.0" }',
    );
    expect(toml).not.toMatch(/path = /);
    // The workspace's repository field is saya's own, not the project's.
    expect(toml).not.toMatch(/^repository/m);
    expect(toml).toContain('edition = "2024"');
    expect(toml).toMatch(/\n\[workspace\]\n/);
    expect(toml).toMatch(/\n\[profile\.release\]\nlto = true\n/);
    expect(toml).not.toMatch(/rubi-|The lab/);
    expect(LEFTOVER.test(toml)).toBe(false);
  });

  it("reaches a checkout relatively from beside it, absolutely from elsewhere", () => {
    expect(pathTo("/home/me/orbit", "/home/me/saya")).toBe("../saya");
    expect(pathTo("/tmp/orbit", "/home/me/saya")).toBe("/home/me/saya");
  });

  it("names this checkout's release: its version, the tag a project depends on, and saya's home", () => {
    const pkg = JSON.parse(readFileSync(join(SAYA_DIR, "saya-tools", "package.json"), "utf8"));
    expect(sayaRelease()).toEqual({
      version: pkg.version,
      tag: `v${pkg.version}`,
      repository: "https://github.com/digster/saya",
    });
  });

  it("names saya's packages at a release: GitHub's shorthand there, plain git elsewhere", () => {
    const release = {
      version: "0.1.0",
      tag: "v0.1.0",
      repository: "https://github.com/digster/saya",
    };
    expect(packageSpec(release, "saya-tools")).toBe("github:digster/saya#v0.1.0&path:/saya-tools");
    expect(
      packageSpec({ ...release, repository: "https://example.org/me/saya.git" }, "saya-run/web"),
    ).toBe("git+https://example.org/me/saya.git#v0.1.0&path:/saya-run/web");
  });

  it("reads which tags a checkout is at, or that it isn't a git checkout", () => {
    const dir = scratch();
    expect(tagsAt(dir)).toBeUndefined();
    const git = (...args: string[]) =>
      spawnSync(
        "git",
        ["-C", dir, "-c", "user.name=t", "-c", "user.email=t@example.org", ...args],
        { encoding: "utf8" },
      );
    git("init", "-q");
    git("commit", "-q", "--allow-empty", "-m", "one");
    expect(tagsAt(dir)).toEqual([]);
    git("tag", "v0.1.0");
    expect(tagsAt(dir)).toEqual(["v0.1.0"]);
  });

  // soccer-sim was warned its checkout was past its tag, and checked by hand that nothing it
  // copied or built on differed: the warning now says which files do.
  it("names what a project copies or builds on: the example, its saya crates and the tools", () => {
    const paths = releasePaths();
    expect(paths[0]).toBe("saya-example");
    expect(paths.at(-1)).toBe("saya-tools");
    for (const crate of ["saya-gfx", "saya-run", "saya-wgsl", "saya-post", "saya-view"]) {
      expect(paths).toContain(crate);
    }
    expect(paths).not.toContain("saya-walk");
  });

  it("lists the files under those paths that differ from a tag, or can't say", () => {
    const dir = scratch();
    const git = (...args: string[]) =>
      spawnSync(
        "git",
        ["-C", dir, "-c", "user.name=t", "-c", "user.email=t@example.org", ...args],
        { encoding: "utf8" },
      );
    const write = (path: string, text: string) => {
      mkdirSync(join(dir, path, ".."), { recursive: true });
      writeFileSync(join(dir, path), text);
    };
    git("init", "-q");
    write("saya-example/src/lib.rs", "// the example");
    write("saya-gfx/src/lib.rs", "// the crate");
    write("saya-walk/src/lib.rs", "// the walk");
    git("add", ".");
    git("commit", "-q", "-m", "one");
    const paths = ["saya-example", "saya-gfx", "saya-tools"];
    expect(differingFrom(dir, "v0.1.0", paths)).toBeUndefined(); // no such tag yet
    git("tag", "v0.1.0");
    expect(differingFrom(dir, "v0.1.0", paths)).toEqual([]);
    // A change committed, one not, a new file, and a change the project doesn't take.
    write("saya-gfx/src/lib.rs", "// changed, committed");
    git("commit", "-qam", "two");
    write("saya-example/src/lib.rs", "// changed, not committed");
    write("saya-example/src/new.rs", "// new");
    write("saya-walk/src/lib.rs", "// the walk changed");
    expect(differingFrom(dir, "v0.1.0", paths)).toEqual([
      "saya-example/src/lib.rs",
      "saya-example/src/new.rs",
      "saya-gfx/src/lib.rs",
    ]);
  });

  it("says, past the tag, which files differ, or that none do", () => {
    const release = {
      version: "0.4.0",
      tag: "v0.4.0",
      repository: "https://github.com/digster/saya",
    };
    expect(pastTagNote({ atRelease: true, release, differing: undefined })).toBeUndefined();
    expect(
      pastTagNote({ atRelease: undefined, release: undefined, differing: undefined }),
    ).toBeUndefined();
    expect(pastTagNote({ atRelease: false, release, differing: [] })).toEqual({
      level: "info",
      text: "this checkout is past v0.4.0, but nothing the project copies or builds on differs from it.",
    });
    const some = pastTagNote({
      atRelease: false,
      release,
      differing: ["saya-example/src/look.rs", "saya-gfx/src/text.rs"],
    });
    expect(some?.level).toBe("warn");
    expect(some?.text).toContain("2 file(s)");
    expect(some?.text).toContain("saya-example/src/look.rs, saya-gfx/src/text.rs.");
    expect(some?.text).toContain("git checkout v0.4.0");
    const many = pastTagNote({
      atRelease: false,
      release,
      differing: Array.from({ length: 11 }, (_, i) => `saya-gfx/src/f${i}.rs`),
    });
    expect(many?.text).toContain("f7.rs, and 3 more.");
    // Where git can't say, as before.
    expect(pastTagNote({ atRelease: false, release, differing: undefined })?.text).toContain(
      "builds on v0.4.0's crates",
    );
  });

  it("fills a template's placeholders, and refuses one it doesn't know", () => {
    expect(fillTemplate("{{kebab}} at {{core}}", { kebab: "orbit", core: "../c" })).toBe(
      "orbit at ../c",
    );
    expect(() => fillTemplate("{{nope}}", {})).toThrow(/\{\{nope\}\}/);
  });
});

describe("saya new", () => {
  it(
    "makes a project from the example, renamed, which cargo reads as its own workspace",
    () => {
      const dir = join(scratch(), "my-orbit");
      // On this checkout, by path (`saya new --local`), as saya's own tests make one.
      const project = makeProject({ dir, local: true });
      expect(project.names.pascal).toBe("MyOrbit");
      // Its lockfile is its own graph, at the versions saya is tested with.
      expect(project.lockfileTrimmed).toBe(true);
      for (const file of [
        "Cargo.toml",
        "Cargo.lock",
        ".gitignore",
        "package.json",
        "playwright.config.ts",
        join("stills", "opening.spec.ts"),
        join("ios", "MyOrbit.xcodeproj", "project.pbxproj"),
        join("ios", "MyOrbit", "MyOrbitView.swift"),
        join("ios", "include", "my_orbit.h"),
        join("ios", "Config", "MyOrbit.xcconfig"),
        join("assets", "boulder.glb"),
      ]) {
        expect(project.files).toContain(file);
      }
      // No spelling of the example's name in any text file, the boulder's binary aside.
      const named = project.files.filter(
        (f) => !f.endsWith(".glb") && LEFTOVER.test(readFileSync(join(dir, f), "utf8")),
      );
      expect(named).toEqual([]);
      // The iOS app finds the project's workspace, one folder above ios/, and builds its library.
      expect(readFileSync(join(dir, "ios", "Config", "build-rust.sh"), "utf8")).toContain(
        'CORE="$SRCROOT/.."',
      );
      expect(statSync(join(dir, "ios", "Config", "build-rust.sh")).mode & 0o111).not.toBe(0);
      expect(readFileSync(join(dir, "ios", "Config", "MyOrbit.xcconfig"), "utf8")).toContain(
        "SAYA_CORE = $(SRCROOT)/..\n",
      );
      // The page loads the project's module and the class its crate makes.
      const main = readFileSync(join(dir, "web", "main.js"), "utf8");
      expect(main).toContain('import init, { WebMyOrbit } from "./pkg/my_orbit.js";');
      // The scripts reach saya's tools in this checkout.
      const scripts = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
      expect(scripts.name).toBe("my-orbit");
      expect(scripts.devDependencies["@saya/tools"]).toBe(`link:${join(SAYA_DIR, "saya-tools")}`);
      expect(readFileSync(join(dir, "Cargo.toml"), "utf8")).toContain(
        `saya-gfx = { path = "${join(SAYA_DIR, "saya-gfx")}" }`,
      );
      expect(project.atRelease).toBeUndefined();
      // It builds with the toolchain saya is built with, and its targets: the page's wasm32 and
      // the iPhone's (a project in /tmp found the machine's default, with no wasm32).
      expect(project.files).toContain("rust-toolchain.toml");
      expect(pin(readFileSync(join(dir, "rust-toolchain.toml"), "utf8"))).toBe(
        pin(readFileSync(join(SAYA_DIR, "rust-toolchain.toml"), "utf8")),
      );
      // cargo takes it as a workspace of its own, its module named for it.
      const read = readProject(dir);
      expect([read.name, read.artifact, read.workspaceRoot]).toEqual(["my-orbit", "my_orbit", dir]);
    },
    CARGO_TIMEOUT,
  );

  it(
    "makes a project on saya's release by default: its crates and its tools from the tag",
    () => {
      const dir = join(scratch(), "orbit");
      // A repository that isn't there, so nothing is fetched: what's written is what's tested.
      const release = { version: "0.1.0", tag: "v0.1.0", repository: "file:///nowhere/saya" };
      const project = makeProject({ dir, release });
      const toml = readFileSync(join(dir, "Cargo.toml"), "utf8");
      expect(toml).toContain('saya-gfx = { git = "file:///nowhere/saya", tag = "v0.1.0" }');
      expect(toml).toMatch(
        /saya-run = \{ git = "file:\/\/\/nowhere\/saya", tag = "v0.1.0", features = \["window", "c"\] \}/,
      );
      expect(toml).not.toMatch(/path = /);
      const scripts = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
      expect(scripts.devDependencies["@saya/tools"]).toBe(
        "git+file:///nowhere/saya#v0.1.0&path:/saya-tools",
      );
      expect(readFileSync(join(dir, "README.md"), "utf8")).toContain("v0.1.0");
      // Its lockfile can't be trimmed without fetching the tag; its first build does that.
      expect(project.lockfileTrimmed).toBe(false);
      expect(project.files).toContain("Cargo.lock");
    },
    CARGO_TIMEOUT,
  );

  it(
    "refuses a folder in use and a bad name, writing nothing",
    () => {
      const used = scratch();
      writeFileSync(join(used, "notes.txt"), "mine");
      expect(() => makeProject({ dir: used, name: "orbit", local: true })).toThrow(/isn't empty/);
      expect(readdirSync(used)).toEqual(["notes.txt"]);
      const parent = scratch();
      expect(() => makeProject({ dir: join(parent, "Bad_Name"), local: true })).toThrow(
        /can't name a project/,
      );
      expect(readdirSync(parent)).toEqual([]);
      mkdirSync(join(parent, "empty"));
      expect(
        makeProject({ dir: join(parent, "empty"), name: "orbit", local: true }).names.kebab,
      ).toBe("orbit");
    },
    CARGO_TIMEOUT,
  );
});
