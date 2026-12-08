// WebGPU as wgpu expects to find it, on browsers that implement less of the spec (Safari).
//
// saya's WebGPU fill (`@saya/run/fill`; graphics library plan, checkpoint 6, where the lab's
// `compat.ts` and the example's copy became this one file). wgpu's web backend reads every
// property it knows on `GPUSupportedLimits` and `GPUAdapterInfo` straight into Rust numbers and
// booleans. A browser that lacks one hands back `undefined`: the dev build's bindings then throw
// ("expected a number argument, found undefined") deep inside the async start, where nothing
// catches it, and the release build reads it as 0 and asks for a device with a limit of 0. Safari
// 26 lacks the subgroup sizes at least.
//
// So before a page's module first touches WebGPU, `fillMissingWebGpu` fills in each property the
// browser lacks with what it can safely mean:
//
// - A limit is the spec's default. Every WebGPU device supports at least the defaults, and a
//   limit the browser doesn't implement imposes nothing.
// - The subgroup sizes are wgpu's own for an adapter without subgroups (4 and 128), and
//   `isFallbackAdapter` is false.
//
// And because a browser rejects a device request naming a limit it doesn't know (the spec says
// so), the limits filled in are taken out of `requestDevice`'s `requiredLimits` again: they're
// only ever asked at their defaults, which every device has. `fillUndefinedWebGpu` does the same
// for a real adapter that declares a property but leaves it `undefined`, and `unreadProperty`
// names the property from the error if wgpu still meets one. Nothing changes on a browser that
// has them all (Chrome today).

/**
 * The WebGPU spec's default for every limit wgpu reads (its `map_wgt_limits`); a test holds the
 * list to the wgpu cargo resolved. wgpu 31 added the four per-stage storage limits.
 */
export const DEFAULT_LIMITS = Object.freeze({
  maxTextureDimension1D: 8192,
  maxTextureDimension2D: 8192,
  maxTextureDimension3D: 2048,
  maxTextureArrayLayers: 256,
  maxBindGroups: 4,
  maxBindGroupsPlusVertexBuffers: 24,
  maxBindingsPerBindGroup: 1000,
  maxDynamicUniformBuffersPerPipelineLayout: 8,
  maxDynamicStorageBuffersPerPipelineLayout: 4,
  maxSampledTexturesPerShaderStage: 16,
  maxSamplersPerShaderStage: 16,
  maxStorageBuffersPerShaderStage: 8,
  maxStorageBuffersInVertexStage: 8,
  maxStorageBuffersInFragmentStage: 8,
  maxStorageTexturesPerShaderStage: 4,
  maxStorageTexturesInVertexStage: 4,
  maxStorageTexturesInFragmentStage: 4,
  maxUniformBuffersPerShaderStage: 12,
  maxUniformBufferBindingSize: 65536,
  maxStorageBufferBindingSize: 134217728,
  minUniformBufferOffsetAlignment: 256,
  minStorageBufferOffsetAlignment: 256,
  maxVertexBuffers: 8,
  maxBufferSize: 268435456,
  maxVertexAttributes: 16,
  maxVertexBufferArrayStride: 2048,
  maxInterStageShaderVariables: 16,
  maxColorAttachments: 8,
  maxColorAttachmentBytesPerSample: 32,
  maxComputeWorkgroupStorageSize: 16384,
  maxComputeInvocationsPerWorkgroup: 256,
  maxComputeWorkgroupSizeX: 256,
  maxComputeWorkgroupSizeY: 256,
  maxComputeWorkgroupSizeZ: 64,
  maxComputeWorkgroupsPerDimension: 65535,
});

/** What wgpu reads on `GPUAdapterInfo` beyond its strings, for an adapter without subgroups. */
export const DEFAULT_ADAPTER_INFO = Object.freeze({
  subgroupMinSize: 4,
  subgroupMaxSize: 128,
  isFallbackAdapter: false,
});

/** The limits filled in so far, which a device request must not name; shared by both fills. */
const unknown = new Set();
const installed = new WeakSet();

/** Gives `prototype` a read-only getter `name` returning `value`, unless it has one. */
function fill(prototype, name, value) {
  if (name in prototype) return false;
  Object.defineProperty(prototype, name, {
    configurable: true,
    enumerable: true,
    get: () => value,
  });
  return true;
}

/**
 * Makes `prototype`'s getter `name` return `value` where the browser's own returns `undefined`:
 * a browser that declares a property it doesn't implement. False where there's no getter to wrap.
 */
function fillUndefined(prototype, name, value) {
  const own = Object.getOwnPropertyDescriptor(prototype, name);
  if (!own?.get) return false;
  const get = own.get;
  Object.defineProperty(prototype, name, {
    configurable: true,
    enumerable: own.enumerable,
    get() {
      const ret = get.call(this);
      return ret === undefined ? value : ret;
    },
  });
  return true;
}

/**
 * Wraps `adapter`'s `requestDevice` once, so a device request never names a limit in `unknown`;
 * only when this call `filled` a limit, so a browser that has them all keeps its own.
 */
function askOnlyForKnownLimits(adapter, filled) {
  if (!adapter || filled.length === 0 || installed.has(adapter)) return;
  installed.add(adapter);
  const requestDevice = adapter.requestDevice;
  Object.defineProperty(adapter, "requestDevice", {
    configurable: true,
    writable: true,
    value: function (descriptor) {
      if (!descriptor?.requiredLimits) return requestDevice.call(this, descriptor);
      const known = Object.fromEntries(
        Object.entries(descriptor.requiredLimits).filter(([name]) => !unknown.has(name)),
      );
      return requestDevice.call(this, { ...descriptor, requiredLimits: known });
    },
  });
}

/**
 * Fills in what `globals`' WebGPU lacks. Safe to call more than once: the second call finds
 * everything there and changes nothing. Returns what it filled in.
 */
export function fillMissingWebGpu(globals = globalThis) {
  const limits = globals.GPUSupportedLimits?.prototype;
  const info = globals.GPUAdapterInfo?.prototype;
  const filledLimits = limits
    ? Object.entries(DEFAULT_LIMITS).flatMap(([name, value]) =>
        fill(limits, name, value) ? [name] : [],
      )
    : [];
  const filledInfo = info
    ? Object.entries(DEFAULT_ADAPTER_INFO).flatMap(([name, value]) =>
        fill(info, name, value) ? [name] : [],
      )
    : [];
  // Ask the browser only for limits it knows: the filled-in ones are at their defaults anyway.
  for (const name of filledLimits) unknown.add(name);
  askOnlyForKnownLimits(globals.GPUAdapter?.prototype, filledLimits);
  return { limits: filledLimits, adapterInfo: filledInfo };
}

/**
 * Checks a real adapter after {@link fillMissingWebGpu}: a property a browser declares but leaves
 * `undefined` (which the first fill, finding it there, passes over) is given the same default,
 * on its prototype, so the adapter wgpu asks for reads it too. Returns what it filled in.
 */
export function fillUndefinedWebGpu(adapter) {
  const limits = adapter?.limits;
  const info = adapter?.info;
  const filledLimits = limits
    ? Object.entries(DEFAULT_LIMITS).flatMap(([name, value]) =>
        limits[name] === undefined && fillUndefined(Object.getPrototypeOf(limits), name, value)
          ? [name]
          : [],
      )
    : [];
  const filledInfo = info
    ? Object.entries(DEFAULT_ADAPTER_INFO).flatMap(([name, value]) =>
        info[name] === undefined && fillUndefined(Object.getPrototypeOf(info), name, value)
          ? [name]
          : [],
      )
    : [];
  for (const name of filledLimits) unknown.add(name);
  askOnlyForKnownLimits(adapter ? Object.getPrototypeOf(adapter) : undefined, filledLimits);
  return { limits: filledLimits, adapterInfo: filledInfo };
}

/**
 * The property wgpu read and found `undefined`, from the error the bindings threw: their glue
 * names each read after its property (`__wbg_subgroupMinSize_…`). Undefined if it doesn't say.
 */
export function unreadProperty(error) {
  const text = `${error?.stack ?? ""} ${error?.message ?? ""}`;
  return /__wbg_([A-Za-z0-9]+)_[0-9a-f]{8,}/.exec(text)?.[1];
}
