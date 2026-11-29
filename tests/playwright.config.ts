import { defineConfig, devices } from "@playwright/test";
import { pageServer, SNAPSHOT_PATHS, softwareGpu, STILL_MATCH } from "@saya/tools/stills";

/**
 * saya's example page in a browser (`pnpm test:example`): its page, its stills and a project made
 * from it by `saya new`. `saya serve` (`@saya/tools`) builds the example's WebAssembly module and
 * serves its page, without watching, so the page is served exactly as it is on disk.
 * WebGPU on SwiftShader, Chromium's software GPU, so it draws the same on any machine.
 */

/** Its own port, apart from `pnpm example:web`'s 5180, which may be open beside it. */
const PORT = 5181;

export default defineConfig({
  testDir: "./example",
  outputDir: "./test-results/example",
  // The stills' pictures, by platform: a still on SwiftShader matches on any machine of that OS.
  snapshotPathTemplate: SNAPSHOT_PATHS,
  // A few stray pixels (a sub-pixel edge) may differ; a changed look moves thousands.
  expect: { toMatchSnapshot: { ...STILL_MATCH } },
  fullyParallel: false,
  workers: 1,
  forbidOnly: Boolean(process.env["CI"]),
  reporter: process.env["CI"] ? "github" : "list",
  // The first frame on a software GPU, after its pipelines compile.
  timeout: 120_000,
  use: {
    ...devices["Desktop Chrome"],
    // Full Chromium on SwiftShader, as saya's stills are drawn.
    ...softwareGpu(),
    viewport: { width: 960, height: 600 },
    deviceScaleFactor: 1,
    baseURL: `http://127.0.0.1:${PORT}`,
    trace: "retain-on-failure",
  },
  // Builds the module (the dev profile, with wasm-bindgen's checks in its glue) and serves it.
  webServer: pageServer({ dir: "../saya-example", port: PORT }),
});
