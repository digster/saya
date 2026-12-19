import { expect, test } from "@playwright/test";
import { assertSoftwareGpu, canvasRgba, expectStill, png } from "@saya/tools/stills";

/**
 * saya's walk's stills (the additions plan): its page drawn offscreen on WebGPU on SwiftShader,
 * Chromium's software GPU (the config asks for it by flag), so a still comes out the same on any
 * machine. Each is one capture, drawn alone with no history, and each shows the readout
 * (checkpoint 9) in its corner: a dash for the frame's time, as no frame came before it. A
 * checkpoint that adds to the walk adds the stills that show it.
 *
 * Re-record after a change meant to alter the look with `pnpm test:walk --update-snapshots`, and
 * look at every changed picture first.
 */

/** The stills' size: the viewport's, one device pixel to a CSS pixel. */
const SIZE = { width: 960, height: 600 } as const;

/** Each still: its name, and what the address adds to `?offscreen`. */
const STILLS: readonly { readonly name: string; readonly query: string }[] = [
  // Where the walk opens: the box ahead, the boulder beside it, far boulders as cards.
  { name: "opening", query: "" },
  // The same without the post-processing.
  { name: "post-off", query: "post=off" },
  // From out on the floor, looking back across it: the lamp (checkpoint 7) and its pool of light
  // before the town.
  { name: "far-side", query: "at=-8,9&turn=-40&pitch=-4" },
  // Where the walk opens, from the camera following the walker (saya-view's, checkpoint 3).
  { name: "follow", query: "view=follow" },
  // And from straight above, the walker in the middle (an orthographic camera).
  { name: "above", query: "view=above" },
  // The town (checkpoint 6): the house of Kenney's wall and roof pieces, its fountain's water
  // blended, its props, each read from its own file.
  { name: "town", query: "at=5,-2&turn=-35&pitch=-8" },
  // Where the walk opens, drawn as facets (checkpoint 7): each triangle lit by its own face.
  { name: "facets", query: "facets=on" },
  // Where the walk opens with B's boxes (checkpoint 9): every copy the camera keeps, boxed.
  { name: "boxes", query: "boxes=on" },
  // The figure walking its loop (checkpoint 10), at two fixed times of it: at the start, and
  // 1.4 seconds on, mid-stride and further round.
  { name: "figure-start", query: "at=-6,5.5&turn=-5&pitch=-7" },
  { name: "figure-later", query: "at=-6,5.5&turn=-5&pitch=-7&time=1.4" },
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
    await assertSoftwareGpu(page);
    await page.waitForFunction(() => "__SAYA__" in window, null, { timeout: 100_000 });
    expect(errors).toEqual([]);
    const rgba = await canvasRgba(page);
    expect(rgba.length).toBe(SIZE.width * SIZE.height * 4);
    await expectStill(png(rgba, SIZE.width, SIZE.height), `${still.name}.png`);
  });
}
