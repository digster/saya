// saya's WebGPU fill (`@saya/run/fill`, fill.js): what it fills in, at which values, and how a
// device request is kept to the limits the browser knows. Every WebGPU class here is a plain
// prototype standing in for a browser's.

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import {
  DEFAULT_ADAPTER_INFO,
  DEFAULT_LIMITS,
  fillMissingWebGpu,
  fillUndefinedWebGpu,
  unreadProperty,
  type WebGpuGlobals,
} from "../fill.js";

/** cargo can take a while on its first run after the machine sat idle (LEARNINGS). */
const CARGO_TIMEOUT = 60_000;

/**
 * The JavaScript names of the limits wgpu's web backend reads into Rust numbers, from the source
 * of the wgpu this workspace builds with (`cargo metadata` says where it is): each
 * `limits.<name>()` read in its `map_wgt_limits`, named as its `set_properties!` list pairs it.
 */
function limitsWgpuReads(): string[] {
  const workspace = join(dirname(fileURLToPath(import.meta.url)), "../../..");
  const metadata = JSON.parse(
    execFileSync("cargo", ["metadata", "--format-version", "1", "--locked"], {
      cwd: workspace,
      encoding: "utf8",
      maxBuffer: 64 * 1024 * 1024,
    }),
  ) as { packages: { name: string; manifest_path: string }[] };
  const wgpu = metadata.packages.find((p) => p.name === "wgpu");
  if (!wgpu) throw new Error("cargo metadata names no wgpu");
  const source = readFileSync(join(dirname(wgpu.manifest_path), "src/backend/webgpu.rs"), "utf8");
  const mapping = source.slice(source.indexOf("fn map_wgt_limits"));
  const body = mapping.slice(0, mapping.indexOf("\n}\n"));
  const read = [...body.matchAll(/limits\s*\.([a-z0-9_]+)\(\)/g)].map((m) => m[1]!);
  const jsName = new Map(
    [...source.matchAll(/\(([A-Za-z0-9]+), ([a-z0-9_]+)\)/g)].map((m) => [m[2]!, m[1]!]),
  );
  return read.map((name) => {
    const js = jsName.get(name);
    if (!js) throw new Error(`wgpu reads ${name}, which its set_properties! list doesn't name`);
    return js;
  });
}

/** A browser's WebGPU classes, with only the limits and adapter facts given, as plain prototypes. */
function browser(limits: Record<string, number>, info: Record<string, number | boolean>) {
  const requests: unknown[] = [];
  const limitsPrototype = {};
  const infoPrototype = {};
  for (const [name, value] of Object.entries(limits)) {
    Object.defineProperty(limitsPrototype, name, { get: () => value });
  }
  for (const [name, value] of Object.entries(info)) {
    Object.defineProperty(infoPrototype, name, { get: () => value });
  }
  const adapterPrototype = {
    requestDevice(descriptor?: { label?: string; requiredLimits?: object }): unknown {
      requests.push(descriptor);
      return descriptor;
    },
  };
  const globals: WebGpuGlobals = {
    GPUSupportedLimits: { prototype: limitsPrototype },
    GPUAdapterInfo: { prototype: infoPrototype },
    GPUAdapter: { prototype: adapterPrototype },
  };
  return {
    globals,
    requests,
    // What the browser hands out: objects on those prototypes.
    limits: Object.create(limitsPrototype) as Record<string, number>,
    info: Object.create(infoPrototype) as Record<string, number | boolean>,
    adapter: Object.create(adapterPrototype) as typeof adapterPrototype,
  };
}

describe("WebGPU as wgpu expects it", () => {
  it("fills in what a browser like Safari lacks, at the spec's defaults", () => {
    const { maxBindGroupsPlusVertexBuffers: _, ...safari } = DEFAULT_LIMITS;
    const page = browser({ ...safari, maxTextureDimension2D: 16384 }, {});
    const filled = fillMissingWebGpu(page.globals);
    expect(filled.limits).toEqual(["maxBindGroupsPlusVertexBuffers"]);
    expect(filled.adapterInfo).toEqual(["subgroupMinSize", "subgroupMaxSize", "isFallbackAdapter"]);
    expect(page.limits["maxBindGroupsPlusVertexBuffers"]).toBe(24);
    // The browser's own values stay its own.
    expect(page.limits["maxTextureDimension2D"]).toBe(16384);
    expect(page.info["subgroupMinSize"]).toBe(4);
    expect(page.info["subgroupMaxSize"]).toBe(128);
    expect(page.info["isFallbackAdapter"]).toBe(false);
  });

  it("asks the browser only for limits it knows", () => {
    const { maxBindGroupsPlusVertexBuffers: _, ...safari } = DEFAULT_LIMITS;
    const page = browser(safari, DEFAULT_ADAPTER_INFO);
    fillMissingWebGpu(page.globals);
    page.adapter.requestDevice({
      label: "rubirium",
      requiredLimits: { maxBindGroups: 4, maxBindGroupsPlusVertexBuffers: 24 },
    });
    expect(page.requests).toEqual([{ label: "rubirium", requiredLimits: { maxBindGroups: 4 } }]);
  });

  it("changes nothing on a browser that has it all, however often it runs", () => {
    const page = browser(DEFAULT_LIMITS, DEFAULT_ADAPTER_INFO);
    const requestDevice = page.globals.GPUAdapter!.prototype.requestDevice;
    expect(fillMissingWebGpu(page.globals)).toEqual({ limits: [], adapterInfo: [] });
    expect(fillMissingWebGpu(page.globals)).toEqual({ limits: [], adapterInfo: [] });
    expect(page.globals.GPUAdapter!.prototype.requestDevice).toBe(requestDevice);
  });

  it("does nothing where there's no WebGPU at all", () => {
    expect(fillMissingWebGpu({})).toEqual({ limits: [], adapterInfo: [] });
  });

  it("wraps requestDevice once, however often it runs", () => {
    const { maxBindGroupsPlusVertexBuffers: _, ...safari } = DEFAULT_LIMITS;
    const page = browser(safari, {});
    fillMissingWebGpu(page.globals);
    const wrapped = page.globals.GPUAdapter!.prototype.requestDevice;
    fillMissingWebGpu(page.globals);
    expect(page.globals.GPUAdapter!.prototype.requestDevice).toBe(wrapped);
  });

  it("fills what a real adapter declares but leaves undefined, and no more", () => {
    const limits = {};
    Object.defineProperty(limits, "maxBindGroups", { configurable: true, get: () => 4 });
    Object.defineProperty(limits, "maxColorAttachments", {
      configurable: true,
      get: () => undefined,
    });
    const info = {};
    Object.defineProperty(info, "subgroupMinSize", { configurable: true, get: () => undefined });
    const requests: unknown[] = [];
    const adapterPrototype = {
      requestDevice(descriptor?: { requiredLimits?: object }): unknown {
        requests.push(descriptor);
        return descriptor;
      },
      get limits() {
        return Object.create(limits) as object;
      },
      get info() {
        return Object.create(info) as object;
      },
    };
    const adapter = Object.create(adapterPrototype) as typeof adapterPrototype;
    const filled = fillUndefinedWebGpu(adapter);
    expect(filled.limits).toContain("maxColorAttachments");
    expect(filled.limits).not.toContain("maxBindGroups");
    expect(filled.adapterInfo).toContain("subgroupMinSize");
    const read = adapter.limits as Record<string, number>;
    expect([read["maxColorAttachments"], read["maxBindGroups"]]).toEqual([8, 4]);
    expect((adapter.info as Record<string, number>)["subgroupMinSize"]).toBe(4);
    // The browser doesn't really know the limit, so a device request doesn't name it.
    adapter.requestDevice({ requiredLimits: { maxBindGroups: 4, maxColorAttachments: 8 } });
    expect(requests).toEqual([{ requiredLimits: { maxBindGroups: 4 } }]);
    expect(fillUndefinedWebGpu(null)).toEqual({ limits: [], adapterInfo: [] });
  });

  // wgpu reads every limit it knows, and each wgpu release can know more: wgpu 31 read four
  // limits wgpu 30 didn't, which a browser that lacks them would have tripped it on. So the list
  // is held to wgpu's own web backend, the version cargo resolved for this workspace.
  it(
    "has a default for every limit the workspace's wgpu reads",
    () => {
      const read = limitsWgpuReads();
      expect(read.length).toBeGreaterThan(30);
      expect(read.filter((name) => !(name in DEFAULT_LIMITS))).toEqual([]);
    },
    CARGO_TIMEOUT,
  );

  it("names the property wgpu read from the error its bindings threw", () => {
    const thrown = new Error("expected a number argument, found undefined");
    thrown.stack =
      "_assertNum@http://localhost:5180/pkg/saya_example.js:1809:4\n" +
      "__wbg_maxColorAttachmentBytesPerSample_d6dffc4ad89f024c@http://localhost:5180/pkg/saya_example.js:520:13";
    expect(unreadProperty(thrown)).toBe("maxColorAttachmentBytesPerSample");
    expect(unreadProperty(new Error("something else"))).toBeUndefined();
    expect(unreadProperty(undefined)).toBeUndefined();
  });
});
