import { describe, expect, it } from "vitest";
import { STEPS } from "./check-mac.ts";

// `pnpm check:mac` checks Metal through the example's headless check, and the GPU tests on the
// Mac's own GPU, where a test that finds no GPU must fail rather than pass.

describe("check:mac", () => {
  it("checks every pipeline through Metal with the example's headless check", () => {
    const checks = STEPS.filter((step) => step.args.includes("--check"));
    expect(checks.map((step) => step.args[step.args.indexOf("-p") + 1])).toEqual(["saya-example"]);
  });

  it("runs the GPU tests requiring a GPU", () => {
    const tests = STEPS.find((step) => step.args[0] === "test");
    expect(tests?.args).toContain("saya-run");
    expect(tests?.args).toContain("saya-example");
    expect(tests?.env?.["SAYA_REQUIRE_GPU"]).toBe("1");
  });
});
