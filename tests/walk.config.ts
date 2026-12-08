import { defineConfig, devices } from "@playwright/test";
import { pageServer, SNAPSHOT_PATHS, softwareGpu, STILL_MATCH } from "@saya/tools/stills";

/**
 * saya's walk in a browser (`pnpm test:walk`, the additions plan): its page steered by real keys,
 * a mouse and a made-up pad, and its stills. `saya serve` builds the walk's module and serves its
 * page without watching, so it's served exactly as it is on disk. WebGPU on SwiftShader,
 * Chromium's software GPU, as the example's suite draws (playwright.config.ts).
 */

/** Its own port, apart from the example's suite's 5181 and `pnpm example:web`'s 5180. */
const PORT = 5182;

export default defineConfig({
  testDir: "./walk",
  outputDir: "./test-results/walk",
  snapshotPathTemplate: SNAPSHOT_PATHS,
  expect: { toMatchSnapshot: { ...STILL_MATCH } },
  fullyParallel: false,
  workers: 1,
  forbidOnly: Boolean(process.env["CI"]),
  reporter: process.env["CI"] ? "github" : "list",
  timeout: 120_000,
  use: {
    ...devices["Desktop Chrome"],
    ...softwareGpu(),
    viewport: { width: 960, height: 600 },
    deviceScaleFactor: 1,
    baseURL: `http://127.0.0.1:${PORT}`,
    trace: "retain-on-failure",
  },
  webServer: pageServer({ dir: "../saya-walk", port: PORT }),
});
