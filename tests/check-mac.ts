/**
 * `pnpm check:mac`: what only a Mac can show of saya, in one command. The cloud container checks
 * every shader through naga and Metal's language, compiles for iOS and macOS, and draws on
 * software Vulkan (lavapipe) and software WebGPU (SwiftShader). What it can't do is run Apple's
 * own Metal compiler or draw on a real GPU. So this runs, in order, stopping at nothing:
 *
 * 1. the example's headless check through Metal (`saya-example --check`): every pipeline built;
 * 2. the GPU tests of saya-run and the example on the Mac's GPU, through Metal: frames drawn and
 *    read back, a lost device started again, the C interface drawing to a Metal layer.
 *
 * Then it prints a summary, and what's left to look at by hand (the window, Safari). It exits 1
 * if any step failed. Run it from the repository's root.
 */
import { spawnSync } from "node:child_process";
import { platform } from "node:os";

/** One step: what it checks, and the command that does. */
interface Step {
  readonly name: string;
  readonly command: string;
  readonly args: readonly string[];
  readonly env?: Readonly<Record<string, string>>;
}

export const STEPS: readonly Step[] = [
  {
    name: "Metal: the example's headless check (saya-example --check)",
    command: "cargo",
    args: ["run", "-q", "-p", "saya-example", "--", "--check"],
  },
  {
    name: "Metal: the GPU tests of saya-run and the example",
    command: "cargo",
    args: ["test", "-p", "saya-run", "--all-features", "-p", "saya-example"],
    // On a Mac there's always a GPU: a test that found none would hide a failure.
    env: { SAYA_REQUIRE_GPU: "1" },
  },
];

/** What no command can check: for a person. */
export const BY_HAND: readonly string[] = [
  "pnpm example: the example in its window (drag, scroll, pinch, Esc).",
  "pnpm example:web, then http://localhost:5180/ in Safari and in Chrome.",
  "A project made by saya new from a checkout at the release's tag: pnpm install, pnpm window, pnpm ios.",
];

function main(): void {
  if (platform() !== "darwin") {
    console.warn("check:mac: this isn't a Mac, so Metal isn't what's being checked.");
  }
  const results = STEPS.map((step) => {
    console.log(`\n▶ ${step.name}`);
    const started = Date.now();
    const run = spawnSync(step.command, step.args, {
      stdio: "inherit",
      env: { ...process.env, ...step.env },
    });
    return { name: step.name, ok: run.status === 0, seconds: (Date.now() - started) / 1000 };
  });
  console.log("\ncheck:mac");
  for (const { name, ok, seconds } of results) {
    console.log(`  ${ok ? "✓" : "✗"} ${name} (${seconds.toFixed(0)} s)`);
  }
  console.log("\nAnd by hand:");
  for (const line of BY_HAND) console.log(`  · ${line}`);
  process.exitCode = results.every((r) => r.ok) ? 0 : 1;
}

// Run as a command, not when a test imports the lists.
if (process.argv[1]?.endsWith("check-mac.ts")) main();
