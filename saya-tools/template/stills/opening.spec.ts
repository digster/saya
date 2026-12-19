import { expect, test } from "@playwright/test";
import { assertSoftwareGpu, canvasRgba, expectStill, png } from "@saya/tools/stills";

/**
 * The project's first still: its opening view, drawn offscreen (`?offscreen`: one frame into a
 * capture, shown on a 2D canvas) on the software GPU. Add a still for each view worth holding.
 */

const SIZE = { width: 960, height: 600 } as const;

test("still: opening", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.goto("/?offscreen");
  await assertSoftwareGpu(page);
  await page.waitForFunction(() => "__SAYA__" in window, null, { timeout: 100_000 });
  expect(errors).toEqual([]);
  await expectStill(png(await canvasRgba(page), SIZE.width, SIZE.height), "opening.png");
});
