// A release of saya is one version for everything: the crates (the workspace's version), the two
// packages, and the tag projects depend on (`v<version>`), which @saya/tools also names for the
// @saya/run it installs. And the toolchain file pins the Rust the workspace says it needs, since
// `saya new` copies it into every project.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { packageSpec, SAYA_DIR, sayaRelease, sectionEntries } from "../new.js";

const read = (...path: string[]) => readFileSync(join(SAYA_DIR, ...path), "utf8");
const json = (...path: string[]) => JSON.parse(read(...path));

describe("a release", () => {
  it("is one version: the crates', both packages' and the tag's", () => {
    const release = sayaRelease();
    expect(json("saya-tools", "package.json").version).toBe(release.version);
    expect(json("saya-run", "web", "package.json").version).toBe(release.version);
    expect(release.tag).toBe(`v${release.version}`);
  });

  it("installs @saya/run from its own tag with @saya/tools", () => {
    const tools = json("saya-tools", "package.json");
    expect(tools.dependencies["@saya/run"]).toBe(packageSpec(sayaRelease(), "saya-run/web"));
  });

  it("pins the Rust the workspace needs", () => {
    const needs = JSON.parse(
      sectionEntries(read("Cargo.toml"), "workspace.package").get("rust-version")!,
    );
    const channel = /^channel = "([^"]+)"$/m.exec(read("rust-toolchain.toml"))?.[1];
    expect(channel?.startsWith(`${needs}.`) || channel === needs).toBe(true);
  });
});
