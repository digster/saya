import { expect, test, type Page } from "@playwright/test";

/**
 * saya's walk in a page (the additions plan, checkpoint 2), steered as a person would: real keys
 * held and released, the mouse held for looking or dragged, a gamepad, and the page losing the
 * keyboard. Each reads where the walker went from the page (`__SAYA__.walker()`).
 */

interface Saya {
  readonly ready: boolean;
  readonly error?: string;
}

/** Opens `path`, collects the console's errors, and waits for the page to say how it went. */
async function open(page: Page, path: string): Promise<{ saya: Saya; errors: string[] }> {
  const errors: string[] = [];
  page.on("console", (message) => {
    if (message.type() === "error") errors.push(message.text());
  });
  page.on("pageerror", (error) => errors.push(error.message));
  await page.goto(path);
  const said = () => page.evaluate(() => "__SAYA__" in window);
  await expect
    .poll(async () => errors.length > 0 || (await said()), { timeout: 100_000 })
    .toBe(true);
  const saya = await page.evaluate(
    () => (window as unknown as { __SAYA__?: Saya }).__SAYA__ ?? { ready: false },
  );
  return { saya, errors };
}

/** Where the walker is, [x, y, z, yaw, pitch], once the page has an app to ask: what the poll saw,
 * since this browser's software GPU loses a live page's device about once a second. */
async function walker(page: Page): Promise<number[]> {
  const read = () =>
    page.evaluate(() =>
      (window as unknown as { __SAYA__: { walker(): number[] | null } }).__SAYA__.walker(),
    );
  let seen: number[] | null = null;
  await expect.poll(async () => (seen = await read()), { timeout: 30_000 }).not.toBeNull();
  return seen!;
}

/** How far the walker's eye moved along the floor between two readings. */
function walked(before: number[], after: number[]): number {
  return Math.hypot(after[0]! - before[0]!, after[2]! - before[2]!);
}

/** The offscreen frame's pixels: how many are the box's orange. */
async function orange(page: Page): Promise<number> {
  return page.evaluate(() => {
    const canvas = document.querySelector("canvas")!;
    const { data } = canvas.getContext("2d")!.getImageData(0, 0, canvas.width, canvas.height);
    let count = 0;
    for (let i = 0; i < data.length; i += 4) {
      const [r, g, b] = [data[i]!, data[i + 1]!, data[i + 2]!];
      if (r > g + 25 && g > b + 15) count++;
    }
    return count;
  });
}

test("draws the walk offscreen, with no errors", async ({ page }) => {
  const { saya, errors } = await open(page, "/?offscreen");
  expect(saya.ready).toBe(true);
  expect(errors).toEqual([]);
  expect(await orange(page)).toBeGreaterThan(2_000);
});

test("a held key walks the walker ahead, and its release stops them", async ({ page }) => {
  const { saya, errors } = await open(page, "/");
  expect(saya.ready).toBe(true);
  const start = await walker(page);
  await page.keyboard.down("KeyW");
  await page.waitForTimeout(1_000);
  await page.keyboard.up("KeyW");
  const stopped = await walker(page);
  expect(walked(start, stopped)).toBeGreaterThan(1);
  // Ahead is where they faced: −Z turned by their yaw.
  const yaw = start[3]!;
  const along =
    (stopped[0]! - start[0]!) * -Math.sin(yaw) + (stopped[2]! - start[2]!) * -Math.cos(yaw);
  expect(along).toBeGreaterThan(1);
  await page.waitForTimeout(500);
  expect(walked(stopped, await walker(page))).toBeLessThan(0.05);
  expect(errors.filter((error) => !/lost|destroy/i.test(error))).toEqual([]);
});

test("walks by a key's place whatever it prints, as on a French keyboard", async ({ page }) => {
  await open(page, "/");
  /** Holds the key at `code`'s place, printing `key`, for `ms`. */
  const hold = async (code: string, key: string, ms: number) => {
    const send = (type: string) =>
      page.evaluate(
        (event: { type: string; code: string; key: string }) =>
          window.dispatchEvent(new KeyboardEvent(event.type, { code: event.code, key: event.key })),
        { type, code, key },
      );
    await send("keydown");
    await page.waitForTimeout(ms);
    await send("keyup");
  };
  // On AZERTY the key at Z's place prints w: it walks nowhere.
  const start = await walker(page);
  await hold("KeyZ", "w", 600);
  const after = await walker(page);
  expect(walked(start, after)).toBeLessThan(0.05);
  // And the key at W's place prints z: it walks.
  await hold("KeyW", "z", 600);
  expect(walked(after, await walker(page))).toBeGreaterThan(0.3);
});

test("a key held as the window loses the keyboard is released", async ({ page }) => {
  await open(page, "/");
  await page.keyboard.down("KeyW");
  await page.waitForTimeout(300);
  // Another window took the keyboard: the page hears a blur, and never W's release.
  await page.evaluate(() => window.dispatchEvent(new Event("blur")));
  const there = await walker(page);
  await page.waitForTimeout(600);
  expect(walked(there, await walker(page))).toBeLessThan(0.05);
  await page.keyboard.up("KeyW");
});

test("the mouse turns the walker: held where the browser gives it, dragged where not", async ({
  page,
}) => {
  await open(page, "/");
  const start = await walker(page);
  await page.mouse.move(480, 300);
  await page.mouse.down();
  await page.mouse.move(600, 300, { steps: 6 });
  await page.mouse.up();
  await page.mouse.move(700, 300, { steps: 4 });
  const held = await page.evaluate(() =>
    (window as unknown as { __SAYA__: { mouseHeld(): boolean } }).__SAYA__.mouseHeld(),
  );
  const turned = await walker(page);
  // Turned right, a negative yaw, either way: by the held mouse's motion, or by the drag.
  const change = Math.atan2(Math.sin(turned[3]! - start[3]!), Math.cos(turned[3]! - start[3]!));
  expect(change).toBeLessThan(-0.1);
  test.info().annotations.push({
    type: "mouse",
    description: held ? "held (pointer lock given)" : "dragged (pointer lock not given here)",
  });
});

test("a gamepad's left stick walks the walker", async ({ page }) => {
  // A pad in the standard layout, its left stick pushed away, as the Gamepad API gives one.
  await page.addInitScript(() => {
    const pad = {
      index: 0,
      id: "made-up pad",
      connected: true,
      mapping: "standard",
      timestamp: 0,
      buttons: Array.from({ length: 17 }, () => ({ value: 0, pressed: false, touched: false })),
      axes: [0, -1, 0, 0],
    };
    Object.defineProperty(navigator, "getGamepads", { value: () => [pad] });
  });
  await open(page, "/");
  const start = await walker(page);
  await page.waitForTimeout(800);
  expect(walked(start, await walker(page))).toBeGreaterThan(0.5);
});

test("a lost GPU device starts the walk again where the walker stood", async ({ page }) => {
  await open(page, "/");
  await page.keyboard.down("KeyD");
  await page.waitForTimeout(400);
  await page.keyboard.up("KeyD");
  const restarts = () =>
    page.evaluate(() =>
      (window as unknown as { __SAYA__: { restarts(): number } }).__SAYA__.restarts(),
    );
  const before = await walker(page);
  const started = await restarts();
  await page.evaluate(() => (window as unknown as { __SAYA__: { lose(): void } }).__SAYA__.lose());
  await expect.poll(restarts, { timeout: 60_000 }).toBeGreaterThan(started);
  const after = await walker(page);
  expect(walked(before, after)).toBeLessThan(1e-3);
  expect(Math.abs(after[3]! - before[3]!)).toBeLessThan(1e-4);
});

test("reads its pictures by name, fetched from assets/ beside the page", async ({ page }) => {
  const fetched: string[] = [];
  page.on("response", (response) => {
    const path = new URL(response.url()).pathname;
    if (path.startsWith("/assets/")) fetched.push(`${path} ${response.status()}`);
  });
  const { saya, errors } = await open(page, "/?offscreen");
  expect(saya.ready).toBe(true);
  expect(errors).toEqual([]);
  expect(fetched).toContain("/assets/ground.jpg 200");
  expect(fetched).toContain("/assets/sign.png 200");
  expect(fetched).toContain("/assets/leaf.png 200");
  // Kenney's models (checkpoint 6), and the palette each town file names beside itself.
  expect(fetched).toContain("/assets/kenney/nature/tree_oak.glb 200");
  expect(fetched).toContain("/assets/kenney/town/Textures/colormap.png 200");
  expect(fetched.filter((f) => f.startsWith("/assets/kenney/")).length).toBeGreaterThan(40);
  expect(fetched.filter((f) => !f.endsWith(" 200"))).toEqual([]);
});

test("a model missing from assets/, or a file it names beside itself, stops the walk saying which", async ({
  page,
}) => {
  for (const missing of ["kenney/nature/tree_oak.glb", "kenney/town/Textures/colormap.png"]) {
    await page.route(`**/assets/${missing}`, (route) => route.fulfill({ status: 404, body: "" }));
    const { saya } = await open(page, "/?offscreen");
    expect(saya.ready).toBe(false);
    expect(saya.error).toContain(missing);
    expect(saya.error).toContain("HTTP 404");
    await page.unroute(`**/assets/${missing}`);
  }
});

test("a picture missing from assets/ stops the walk, saying which", async ({ page }) => {
  await page.route("**/assets/sign.png", (route) => route.fulfill({ status: 404, body: "" }));
  const { saya } = await open(page, "/?offscreen");
  expect(saya.ready).toBe(false);
  expect(saya.error).toContain("sign.png");
  expect(saya.error).toContain("HTTP 404");
});

/** The mean of each channel of the offscreen frame over the square of `half` pixels round `at`. */
async function meanRound(page: Page, at: number[], half: number): Promise<number[]> {
  return page.evaluate(
    ([x, y, reach]) => {
      const canvas = document.querySelector("canvas")!;
      const size = 2 * reach + 1;
      const { data } = canvas
        .getContext("2d")!
        .getImageData(Math.floor(x) - reach, Math.floor(y) - reach, size, size);
      const sum = [0, 0, 0];
      for (let i = 0; i < data.length; i += 4) {
        for (let c = 0; c < 3; c++) sum[c]! += data[i + c]!;
      }
      return sum.map((s) => s / (size * size));
    },
    [at[0]!, at[1]!, half] as const,
  );
}

test("facets face the way their surfaces do, as they do on lavapipe (checkpoint 7)", async ({
  page,
}) => {
  // The box's face toward the walker is flat: drawn as facets it's lit as it was. Turned the
  // wrong way (a GPU's screen y the other way up), it would be lit from behind: dark.
  const faces: number[][] = [];
  for (const query of ["", "&facets=on"]) {
    const { saya, errors } = await open(page, `/?offscreen${query}`);
    expect(saya.ready).toBe(true);
    expect(errors).toEqual([]);
    const said = await page.evaluate(() => {
      const walk = (
        window as unknown as {
          __SAYA__: { facets: boolean; pixelOf(x: number, y: number, z: number): number[] };
        }
      ).__SAYA__;
      return { facets: walk.facets, at: walk.pixelOf(0, 0.5, 0.5) };
    });
    expect(said.facets).toBe(query !== "");
    faces.push(await meanRound(page, said.at, 6));
  }
  const [smooth, faceted] = faces;
  for (let c = 0; c < 3; c++) expect(Math.abs(smooth![c]! - faceted![c]!)).toBeLessThan(4);
});

test("three thousand leaves are drawn in one call (checkpoint 7)", async ({ page }) => {
  const { saya, errors } = await open(page, "/?offscreen");
  expect(saya.ready).toBe(true);
  expect(errors).toEqual([]);
  const drawn = await page.evaluate(
    () => (window as unknown as { __SAYA__: { leavesDrawn: number[] } }).__SAYA__.leavesDrawn,
  );
  expect(drawn).toEqual([1, 6_000]);
});

/** The offscreen frame's light, a value a pixel, and its width. */
async function frameLight(page: Page): Promise<{ light: number[]; width: number }> {
  return page.evaluate(() => {
    const canvas = document.querySelector("canvas")!;
    const { width, height } = canvas;
    const { data } = canvas.getContext("2d")!.getImageData(0, 0, width, height);
    const light: number[] = [];
    for (let i = 0; i < data.length; i += 4) {
      light.push(0.2126 * data[i]! + 0.7152 * data[i + 1]! + 0.0722 * data[i + 2]!);
    }
    return { light, width };
  });
}

/** Of the hard steps in `aliased`, the share `smoothed` softens, as the walk's GPU test counts
 * them (`softened` in saya-walk/tests/gpu.rs). */
function softened(smoothed: number[], aliased: number[], width: number): number {
  const height = aliased.length / width;
  let [soft, steps] = [0, 0];
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      for (const [nx, ny] of [
        [x + 1, y],
        [x, y + 1],
      ] as const) {
        if (nx >= width || ny >= height) continue;
        const [i, j] = [y * width + x, ny * width + nx];
        const [low, high] = [
          Math.min(aliased[i]!, aliased[j]!),
          Math.max(aliased[i]!, aliased[j]!),
        ];
        if (high - low <= 40) continue;
        steps++;
        const inside = (v: number) =>
          v > low + (high - low) * 0.15 && v < high - (high - low) * 0.15;
        if (inside(smoothed[i]!) || inside(smoothed[j]!)) soft++;
      }
    }
  }
  return soft / Math.max(steps, 1);
}

test("drawn with MSAA, the post-processing on, the frame's edges blend (checkpoint 8)", async ({
  page,
}) => {
  const frames: number[][] = [];
  let width = 0;
  for (const query of ["", "&antialias=traa", "&antialias=off"]) {
    const { saya, errors } = await open(page, `/?offscreen${query}`);
    expect(saya.ready).toBe(true);
    expect(errors).toEqual([]);
    const frame = await frameLight(page);
    frames.push(frame.light);
    width = frame.width;
  }
  const [msaa, traa, off] = frames;
  // MSAA softens a good share of the steps a frame drawn with neither has; TRAA, in a capture
  // drawn alone with no frame before it, softens none.
  expect(softened(msaa!, off!, width)).toBeGreaterThan(0.15);
  expect(softened(traa!, off!, width)).toBeLessThan(0.03);
});

test("the readout says the frame's time and its draws, over the frame (checkpoint 9)", async ({
  page,
}) => {
  // Offscreen, drawn alone: no frame's time, and the draws its capture took.
  const { saya, errors } = await open(page, "/?offscreen");
  expect(saya.ready).toBe(true);
  expect(errors).toEqual([]);
  const said = await page.evaluate(
    () => (window as unknown as { __SAYA__: { readout: string } }).__SAYA__.readout,
  );
  expect(said).toMatch(/^– ms · \d+ draws$/);
  // Live, after its frames: their time.
  await page.goto("/");
  await expect
    .poll(
      () =>
        page.evaluate(
          () =>
            (
              window as unknown as { __SAYA__?: { readout?: () => string } }
            ).__SAYA__?.readout?.() ?? "",
        ),
      { timeout: 60_000 },
    )
    .toMatch(/^\d+\.\d ms · \d+ draws$/);
});
