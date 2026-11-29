import { defineConfig } from "vitest/config";

// One Vitest run covers saya's two packages, each with its tests beside it, and the browser
// suite's own helpers (the iOS and Mac checks' lists, not their Playwright specs).
export default defineConfig({
  test: {
    projects: [
      { test: { name: "saya-run", root: "saya-run/web", environment: "node" } },
      // Its own tests, not the template's stills, which a made project runs with Playwright.
      {
        test: {
          name: "saya-tools",
          root: "saya-tools",
          environment: "node",
          include: ["test/**/*.test.ts"],
        },
      },
      {
        test: {
          name: "e2e-helpers",
          root: "tests",
          environment: "node",
          include: ["*.test.ts"],
        },
      },
    ],
  },
});
