// The `saya` command's line: its commands, its flags, and what it refuses.

import { describe, expect, it } from "vitest";
import { parseCommand } from "../cli.js";
import { DEFAULT_PORT } from "../serve.js";

describe("the saya command", () => {
  it("reads a command, a project's folder and its flags", () => {
    expect(parseCommand([])).toEqual({
      command: "help",
      dir: ".",
      profile: "dev",
      port: DEFAULT_PORT,
      watch: true,
    });
    expect(parseCommand(["build", "../orbit", "--release"])).toMatchObject({
      command: "build",
      dir: "../orbit",
      profile: "release",
    });
    expect(parseCommand(["serve", "--port", "6000", "--no-watch"])).toMatchObject({
      command: "serve",
      dir: ".",
      port: 6000,
      watch: false,
    });
  });

  it("refuses what it doesn't know, saying how it's used", () => {
    expect(() => parseCommand(["frobnicate"])).toThrow(
      /unknown command frobnicate[\s\S]*saya build/,
    );
    expect(() => parseCommand(["build", "--port", "1"])).toThrow(/doesn't take --port/);
    expect(() => parseCommand(["serve", "--port", "nope"])).toThrow(/port number/);
    expect(() => parseCommand(["serve", "a", "b"])).toThrow(/unexpected argument b/);
  });

  it("makes a project in a folder it's given, named for it or by --name", () => {
    expect(parseCommand(["new", "../orbit"])).toMatchObject({ command: "new", dir: "../orbit" });
    expect(parseCommand(["new", "../x", "--name", "orbit"])).toMatchObject({
      dir: "../x",
      name: "orbit",
    });
    expect(() => parseCommand(["new"])).toThrow(/needs the new project's folder/);
    expect(() => parseCommand(["new", "x", "--name"])).toThrow(/--name needs a name/);
    expect(() => parseCommand(["new", "x", "--release"])).toThrow(/doesn't take --release/);
    // On the release's tag unless --local asks for this checkout by path.
    expect(parseCommand(["new", "x"]).local).toBeUndefined();
    expect(parseCommand(["new", "x", "--local"])).toMatchObject({ dir: "x", local: true });
    expect(() => parseCommand(["serve", "--local"])).toThrow(/doesn't take --local/);
  });

  it("runs a project's iOS app, or its tests", () => {
    expect(parseCommand(["ios"])).toMatchObject({ command: "ios", dir: "." });
    expect(parseCommand(["ios", "../orbit", "--test"])).toMatchObject({
      dir: "../orbit",
      test: true,
    });
    expect(() => parseCommand(["ios", "--port", "1"])).toThrow(/doesn't take --port/);
  });
});
