import { defineConfig, devices } from "@playwright/test";
import { pageServer, stillsProject } from "@saya/tools/stills";

/**
 * The project's stills (`pnpm stills`): its page drawn offscreen on WebGPU on SwiftShader,
 * Chromium's software GPU, so a still comes out the same on any machine, and compared with the
 * pictures in stills/screenshots/. `pnpm stills:update` records them after a change meant to
 * alter the look: look at every changed picture first.
 */

/** The stills' own port, apart from `pnpm dev`'s 5180, which may be open beside it. */
const PORT = 5181;

export default defineConfig({
  outputDir: "./test-results",
  workers: 1,
  // The first frame on a software GPU, after its pipelines compile.
  timeout: 120_000,
  reporter: "list",
  projects: [
    stillsProject({
      testDir: "./stills",
      viewport: { width: 960, height: 600 },
      baseURL: `http://127.0.0.1:${PORT}`,
      use: devices["Desktop Chrome"],
    }),
  ],
  // Builds the page's module, then serves the page as it is on disk.
  webServer: pageServer({ dir: ".", port: PORT }),
});
