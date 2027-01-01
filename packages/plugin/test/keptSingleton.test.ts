// `keptState()` (view/stateApi.ts): one store per view, whichever module asks.

import { afterEach, describe, expect, it, vi } from "vitest";

afterEach(() => {
  vi.unstubAllGlobals();
  vi.resetModules();
});

describe("keptState()", () => {
  it("answers the same store at every call within a view", async () => {
    // The worker's scope, as the toolkit checks it.
    vi.stubGlobal("postMessage", () => undefined);
    vi.stubGlobal("addEventListener", () => undefined);
    const { keptState } = await import("../src/view/stateApi");
    const first = keptState();
    first.field("tree.sort", "name", (v) => (typeof v === "string" ? v : undefined));
    expect(keptState()).toBe(first);
    expect(() => keptState().field("tree.sort", "name", () => undefined)).toThrow(/twice/);
  });
});
