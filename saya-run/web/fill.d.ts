// The types of fill.js, saya's WebGPU fill (`@saya/run/fill`), for TypeScript that imports it.

/** The WebGPU classes the fill touches, as a browser's `globalThis` has them. */
export interface WebGpuGlobals {
  readonly GPUSupportedLimits?: { readonly prototype: object };
  readonly GPUAdapterInfo?: { readonly prototype: object };
  readonly GPUAdapter?: {
    readonly prototype: { requestDevice(descriptor?: { requiredLimits?: object }): unknown };
  };
}

/** What a run of the fill filled in. */
export interface Filled {
  readonly limits: readonly string[];
  readonly adapterInfo: readonly string[];
}

export const DEFAULT_LIMITS: Readonly<Record<string, number>>;
export const DEFAULT_ADAPTER_INFO: Readonly<Record<string, number | boolean>>;
export function fillMissingWebGpu(globals?: WebGpuGlobals): Filled;
/** An adapter as the second fill reads it: its limits and its facts. */
export interface AdapterLike {
  readonly limits?: object;
  readonly info?: object;
}
export function fillUndefinedWebGpu(adapter: AdapterLike | null | undefined): Filled;
export function unreadProperty(error: unknown): string | undefined;
