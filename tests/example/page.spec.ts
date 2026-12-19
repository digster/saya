import { expect, test, type Page } from "@playwright/test";

/**
 * saya's example page (graphics library plan, checkpoint 1): the same Rust that draws the
 * desktop window, through the browser's WebGPU. Offscreen, it shows a captured frame on a 2D
 * canvas, whose pixels a test can read.
 */

interface Saya {
  readonly ready: boolean;
  readonly error?: string;
  /** What the page's WebGPU fills filled in. */
  readonly filled?: readonly string[];
  readonly width?: number;
  readonly height?: number;
}

/** Opens `path`, collects the console's errors, and waits for the page to say how it went. */
async function open(page: Page, path: string): Promise<{ saya: Saya; errors: string[] }> {
  const errors: string[] = [];
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(message.text());
  });
  page.on("pageerror", (error) => errors.push(error.message));
  await page.goto(path);
  // The page says how it went (`__SAYA__`), or an error says it first.
  const said = () => page.evaluate(() => "__SAYA__" in window);
  await expect
    .poll(async () => errors.length > 0 || (await said()), { timeout: 100_000 })
    .toBe(true);
  const saya = await page.evaluate(
    () => (window as unknown as { __SAYA__?: Saya }).__SAYA__ ?? { ready: false },
  );
  return { saya, errors };
}

/** The offscreen frame's pixels: how many are the box's orange, and the top left corner's (sky). */
async function frame(page: Page): Promise<{ orange: number; corner: number[] }> {
  return page.evaluate(() => {
    const canvas = document.querySelector("canvas")!;
    const { data } = canvas.getContext("2d")!.getImageData(0, 0, canvas.width, canvas.height);
    let orange = 0;
    for (let i = 0; i < data.length; i += 4) {
      const [r, g, b] = [data[i]!, data[i + 1]!, data[i + 2]!];
      if (r > g + 25 && g > b + 15) orange++;
    }
    return { orange, corner: [data[0]!, data[1]!, data[2]!] };
  });
}

/** A frame with the box in it: thousands of orange pixels, and the sky above, bluer than red. */
async function expectTheBox(page: Page): Promise<void> {
  const { orange, corner } = await frame(page);
  expect(orange).toBeGreaterThan(5_000);
  expect(corner[2]!).toBeGreaterThan(corner[0]!);
}

test("draws the box offscreen, with no errors", async ({ page }) => {
  const { saya, errors } = await open(page, "/?offscreen");
  expect(errors).toEqual([]);
  expect(saya).toMatchObject({ ready: true, width: 960, height: 600 });
  await expectTheBox(page);
});

// A page's log reaches the console (sandcastle-sim's wish, docs/wishlists.md): the example says
// it's ready at INFO through `tracing`, which had no subscriber on a page, so the line went nowhere.
test("logs to the console", async ({ page }) => {
  const infos: string[] = [];
  page.on("console", (message) => {
    if (message.type() === "info") infos.push(message.text());
  });
  const { saya, errors } = await open(page, "/?offscreen");
  expect(errors).toEqual([]);
  expect(saya.ready).toBe(true);
  await expect
    .poll(() => infos.find((line) => line.includes("saya example ready")))
    .toMatch(/^saya-example saya_example\S*: saya example ready \(BrowserWebGpu, /);
});

test("draws where WebGPU lacks what Safari's does", async ({ page }) => {
  // Safari 26 has no subgroup sizes on GPUAdapterInfo and, in this test, one limit fewer, and it
  // refuses a device request naming a limit it doesn't know, as the spec says. wgpu reads every
  // one of them, so without saya's fill the module meets `undefined` where it wants a number.
  await page.addInitScript(() => {
    const info = GPUAdapterInfo.prototype as unknown as Record<string, unknown>;
    const limits = GPUSupportedLimits.prototype as unknown as Record<string, unknown>;
    for (const name of ["subgroupMinSize", "subgroupMaxSize", "isFallbackAdapter"])
      delete info[name];
    delete limits["maxBindGroupsPlusVertexBuffers"];
    const requestDevice = GPUAdapter.prototype.requestDevice;
    GPUAdapter.prototype.requestDevice = function (descriptor) {
      const asked = Object.keys(descriptor?.requiredLimits ?? {});
      if (asked.includes("maxBindGroupsPlusVertexBuffers")) {
        return Promise.reject(new TypeError("unknown limit maxBindGroupsPlusVertexBuffers"));
      }
      return requestDevice.call(this, descriptor);
    };
  });
  const { saya, errors } = await open(page, "/?offscreen");
  expect(errors).toEqual([]);
  expect(saya.ready).toBe(true);
  await expectTheBox(page);
});

test("draws where WebGPU declares properties it leaves undefined", async ({ page }) => {
  // A browser may declare a property and not implement it: its getter returns undefined. The
  // first fill finds it there and passes over it; the second, reading a real adapter, fills it.
  await page.addInitScript(() => {
    for (const [prototype, name] of [
      [GPUAdapterInfo.prototype, "subgroupMinSize"],
      [GPUAdapterInfo.prototype, "subgroupMaxSize"],
      [GPUSupportedLimits.prototype, "maxColorAttachmentBytesPerSample"],
    ] as const) {
      Object.defineProperty(prototype, name, { configurable: true, get: () => undefined });
    }
  });
  const { saya, errors } = await open(page, "/?offscreen");
  expect(errors).toEqual([]);
  expect(saya.ready).toBe(true);
  expect(saya.filled).toEqual(
    expect.arrayContaining(["maxColorAttachmentBytesPerSample", "subgroupMinSize"]),
  );
  await expectTheBox(page);
});

/** The live page's camera: where its eye is now. A headless browser's software WebGPU loses
 * its device once frames reach a canvas, and saya's page runner starts the example again each
 * time, so while one starts there's no camera to ask: wait for it. */
async function eye(page: Page): Promise<number[]> {
  const read = () =>
    page.evaluate(() =>
      (window as unknown as { __SAYA__: { eye(): number[] | null } }).__SAYA__.eye(),
    );
  // The eye the poll saw, not a second read: this browser's software GPU loses the live page's
  // device about once a second, so a read just after can land while the page starts again.
  let seen: number[] | null = null;
  await expect.poll(async () => (seen = await read()), { timeout: 30_000 }).not.toBeNull();
  return seen!;
}

/** How far the eye is from what the camera orbits, the box's middle. */
function reach([x, y, z]: number[]): number {
  return Math.hypot(x!, y! - 0.5, z!);
}

test("a drag orbits the camera, and the wheel and a pinch zoom it", async ({ page }) => {
  const { saya, errors } = await open(page, "/");
  expect(saya.ready).toBe(true);
  const before = await eye(page);
  // A drag across the middle of the page, where the box is.
  await page.mouse.move(480, 300);
  await page.mouse.down();
  await page.mouse.move(640, 320, { steps: 8 });
  await page.mouse.up();
  const turned = await eye(page);
  expect(Math.hypot(...turned.map((v, i) => v - before[i]!))).toBeGreaterThan(0.5);
  // The wheel pulls back.
  await page.mouse.wheel(0, 400);
  await expect.poll(async () => reach(await eye(page))).toBeGreaterThan(reach(turned) * 1.2);
  // Safari's trackpad pinch, as its gesture events: spreading the fingers comes closer.
  const far = reach(await eye(page));
  await page.evaluate(() => {
    const canvas = document.querySelector("canvas")!;
    for (const [type, scale] of [
      ["gesturestart", 1],
      ["gesturechange", 1.25],
      ["gesturechange", 1.5],
      ["gestureend", 1.5],
    ] as const) {
      canvas.dispatchEvent(Object.assign(new Event(type, { cancelable: true }), { scale }));
    }
  });
  expect(reach(await eye(page))).toBeLessThan(far * 0.8);
  expect(errors).toEqual([]);
});

test("keeps the box in the middle of a wide window", async ({ page }) => {
  await page.setViewportSize({ width: 1400, height: 500 });
  const { saya } = await open(page, "/?offscreen");
  expect(saya).toMatchObject({ ready: true, width: 1400, height: 500 });
  const centre = await page.evaluate(() => {
    const canvas = document.querySelector("canvas")!;
    const { data, width } = canvas
      .getContext("2d")!
      .getImageData(0, 0, canvas.width, canvas.height);
    let [x, y, n] = [0, 0, 0];
    for (let i = 0; i < data.length; i += 4) {
      const [r, g, b] = [data[i]!, data[i + 1]!, data[i + 2]!];
      if (r > g + 25 && g > b + 15) {
        x += (i / 4) % width;
        y += Math.floor(i / 4 / width);
        n++;
      }
    }
    return [x / n, y / n];
  });
  // The box's orange (its lit side pulls the mean a little) lies near the drawing's middle.
  expect(Math.abs(centre[0]! - 700)).toBeLessThan(60);
  expect(Math.abs(centre[1]! - 250)).toBeLessThan(40);
});

test("draws frames to its canvas, with no errors", async ({ page }) => {
  const { saya, errors } = await open(page, "/");
  expect(saya.ready).toBe(true);
  // A few more frames, then still no errors.
  await page.waitForTimeout(1_000);
  expect(errors).toEqual([]);
});

test("a lost GPU device starts the example again where its camera stood", async ({ page }) => {
  const { saya, errors } = await open(page, "/");
  expect(saya.ready).toBe(true);
  const opening = await eye(page);
  // Turn the camera and pull it back first, so starting again from scratch would show.
  await page.mouse.move(480, 300);
  await page.mouse.down();
  await page.mouse.move(640, 320, { steps: 8 });
  await page.mouse.up();
  await page.mouse.wheel(0, 300);
  await expect.poll(async () => reach(await eye(page))).toBeGreaterThan(reach(opening) * 1.1);
  // The orbit eases on after the drag: wait until it has come to rest.
  let before = await eye(page);
  await expect
    .poll(
      async () => {
        await page.waitForTimeout(200);
        const now = await eye(page);
        const moved = Math.hypot(...now.map((v, i) => v - before[i]!));
        before = now;
        return moved;
      },
      { timeout: 30_000 },
    )
    .toBeLessThan(1e-4);
  const restarts = () =>
    page.evaluate(() =>
      (window as unknown as { __SAYA__: { restarts(): number } }).__SAYA__.restarts(),
    );
  const started = await restarts();
  // The device destroyed, as a browser dropping a tab's would: the runner frees the example and
  // starts another on the same canvas, which carries the camera over. (This browser's software
  // GPU loses devices by itself too, so it may start more than once.)
  await page.evaluate(() => (window as unknown as { __SAYA__: { lose(): void } }).__SAYA__.lose());
  await expect.poll(restarts, { timeout: 60_000 }).toBeGreaterThan(started);
  const after = await eye(page);
  expect(Math.hypot(...after.map((v, i) => v - before[i]!))).toBeLessThan(1e-3);
  // Its distance came over too: still pulled back from where it opened.
  expect(reach(after)).toBeGreaterThan(reach(opening) * 1.1);
  // Nothing but a loss itself reached the console.
  expect(errors.filter((error) => !/lost|destroy/i.test(error))).toEqual([]);
});
