// The `saya` command (@saya/tools; graphics library plan, checkpoint 6): what a saya project
// runs from its folder, or names a project's folder.
//
//   saya build [dir] [--release]                       the page's module, into web/pkg/
//   saya serve [dir] [--release] [--port N] [--no-watch]
//                                                       builds, serves the page, rebuilds on a save
//   saya new <dir> [--name N] [--local]                a new project, made from saya's own example
//   saya ios [dir] [--test]                            its iOS app in a simulator (a Mac's), or its tests
//
// The window needs no command of saya's: it's `cargo run` in the project's folder.

import { WasmBuildError } from "./build.js";
import { runIos } from "./ios.js";
import { makeProject } from "./new.js";
import { buildProject, copyAssets, readProject } from "./project.js";
import { DEFAULT_PORT, serveProject } from "./serve.js";

export const USAGE = `saya: a saya project's tools

  saya build [dir] [--release]             build the page's module into web/pkg/, and copy the
                                           project's assets/ beside the page (web/assets/)
  saya serve [dir] [--release] [--port N] [--no-watch]
                                           build, serve the page at http://localhost:${DEFAULT_PORT}/,
                                           and rebuild and reload it on a save
  saya new <dir> [--name N] [--local]      a new project in <dir>, made from saya's own example,
                                           named for its folder unless --name says, on this
                                           checkout's release tag (--local: on this checkout,
                                           by path, for working on saya itself)
  saya ios [dir] [--test]                  build the iOS app and open it in a simulator, or run its
                                           tests there (a Mac with Xcode)
  saya help                                this

dir is the project's folder (its Cargo.toml and web/), the current one if left out.`;

/** The command line's command and its options; throws on what it doesn't know. */
export function parseCommand(args) {
  const [command = "help", ...rest] = args;
  const options = { command, dir: ".", profile: "dev", port: DEFAULT_PORT, watch: true };
  const flags = {
    build: new Set(["--release"]),
    serve: new Set(["--release", "--port", "--no-watch"]),
    new: new Set(["--name", "--local"]),
    ios: new Set(["--test"]),
    help: new Set(),
  };
  const known = flags[command];
  if (!known) throw new Error(`unknown command ${command}\n\n${USAGE}`);
  let dirGiven = false;
  for (let i = 0; i < rest.length; i++) {
    const arg = rest[i];
    if (arg.startsWith("--")) {
      if (!known.has(arg)) throw new Error(`saya ${command} doesn't take ${arg}\n\n${USAGE}`);
      if (arg === "--release") options.profile = "release";
      else if (arg === "--no-watch") options.watch = false;
      else if (arg === "--test") options.test = true;
      else if (arg === "--local") options.local = true;
      else if (arg === "--name") {
        const name = rest[++i];
        if (!name || name.startsWith("--")) throw new Error("--name needs a name");
        options.name = name;
      } else if (arg === "--port") {
        const port = Number(rest[++i]);
        if (!Number.isInteger(port) || port <= 0 || port > 65535) {
          throw new Error(`--port needs a port number, not ${rest[i]}`);
        }
        options.port = port;
      }
    } else if (!dirGiven && command !== "help") {
      options.dir = arg;
      dirGiven = true;
    } else throw new Error(`unexpected argument ${arg}\n\n${USAGE}`);
  }
  if (command === "new" && !dirGiven) {
    throw new Error(`saya new needs the new project's folder\n\n${USAGE}`);
  }
  return options;
}

/** Runs the command line `args`; resolves with the process's exit code (a server keeps going). */
export async function main(args) {
  let options;
  try {
    options = parseCommand(args);
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    return 2;
  }
  if (options.command === "help") {
    console.log(USAGE);
    return 0;
  }
  try {
    if (options.command === "new") {
      const made = makeProject({
        dir: options.dir,
        name: options.name,
        local: options.local === true,
      });
      const on = made.release ? `saya ${made.release.tag}` : "this checkout of saya, by path";
      console.log(
        `saya: made ${made.names.kebab} in ${made.dir} (${made.files.length} files), on ${on}. From there:`,
      );
      if (made.atRelease === false) {
        console.warn(
          `saya: this checkout isn't at ${made.release.tag}: the project copies its example, but builds on ${made.release.tag}'s crates. ` +
            `Make it from a checkout at the tag (git checkout ${made.release.tag}), or with --local to build on this one.`,
        );
      }
      if (!made.lockfileTrimmed) {
        console.log(
          "saya: (its Cargo.lock is saya's whole workspace's until its first build trims it)",
        );
      }
      console.log("  pnpm install\n  pnpm dev       the page\n  pnpm window    the desktop window");
      console.log("  pnpm ios       the iOS app, in a simulator\n  pnpm stills    its stills");
      return 0;
    }
    if (options.command === "ios") {
      const ok = await runIos(options.dir, {
        test: options.test ?? false,
        log: (line) => console.log(`saya: ${line}`),
      });
      return ok ? 0 : 1;
    }
    const project = readProject(options.dir);
    if (options.command === "build") {
      const built = await buildProject(project, { profile: options.profile, stdio: "inherit" });
      console.log(
        `saya: built ${project.name} (${built.profile}) in ${built.durationMs} ms → ${project.pkgDir}`,
      );
      if (copyAssets(project)) console.log(`saya: copied assets/ → ${project.webAssetsDir}`);
      return 0;
    }
    await serveProject(project, {
      port: options.port,
      profile: options.profile,
      watch: options.watch,
      log: {
        info: (line) => console.log(`saya: ${line}`),
        error: (line) => console.error(`saya: ${line}`),
      },
    });
    console.log("saya: Ctrl+C stops it");
    return 0;
  } catch (error) {
    console.error(`saya: ${error instanceof Error ? error.message : error}`);
    if (error instanceof WasmBuildError && error.output) console.error(error.output);
    return 1;
  }
}
