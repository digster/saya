import { expect, test } from "@playwright/test";
import { assertSoftwareGpu, canvasRgba, expectStill, png } from "@saya/tools/stills";

/**
 * saya's example's stills (graphics library plan, checkpoint 2): its page drawn offscreen on
 * WebGPU on SwiftShader, Chromium's software GPU (the config asks for it by flag), so a still
 * comes out the same on any machine. Each is one capture, drawn alone with no history, read off
 * the 2D canvas the offscreen page shows it on. Unlike Rubirium's stills they keep the
 * post-processing on (but for one view), since showing it is part of what the example is for.
 *
 * Re-record after a change meant to alter the look with `pnpm test:example --update-snapshots`,
 * and look at every changed picture first.
 */

/** The stills' size: the viewport's, one device pixel to a CSS pixel. */
const SIZE = { width: 960, height: 600 } as const;

/** Each still: its name, and what the address adds to `?offscreen`. */
const STILLS: readonly { readonly name: string; readonly query: string }[] = [
  // The opening view: the box, its long shadow, the sky's light, depth of field far behind.
  { name: "default", query: "" },
  // The same without the post-processing: sharp to the horizon, no occlusion in the creases.
  { name: "post-off", query: "post=off" },
  // From above, the shadow's whole shape.
  { name: "above", query: "view=0.3,1,0.4" },
  // Low on the far side, toward the sun: its disc glowing (bloom), the box against the light.
  { name: "sun", query: "view=0.772,-0.04,-0.496" },
  // From the shadow's side, the box's dark face lit only by the sky.
  { name: "shadow-side", query: "view=1,0.35,-0.9" },
];

test.use({ viewport: SIZE, deviceScaleFactor: 1 });

for (const still of STILLS) {
  test(`still: ${still.name}`, async ({ page }) => {
    const errors: string[] = [];
    page.on("console", (message) => {
      if (message.type() === "error") errors.push(message.text());
    });
    page.on("pageerror", (error) => errors.push(error.message));
    await page.goto(`/?offscreen${still.query ? `&${still.query}` : ""}`);
    // The software GPU, as the stills promise.
    await assertSoftwareGpu(page);
    await page.waitForFunction(() => "__SAYA__" in window, null, { timeout: 100_000 });
    expect(errors).toEqual([]);
    const rgba = await canvasRgba(page);
    expect(rgba.length).toBe(SIZE.width * SIZE.height * 4);
    await expectStill(png(rgba, SIZE.width, SIZE.height), `${still.name}.png`);
  });
}
