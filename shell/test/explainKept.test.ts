// @vitest-environment jsdom
// Explain's cache with its answers kept across sessions (state/explain.ts, `ExplainKept`): a kept
// answer is shown without asking, a new one is kept, a failure is not.

import { describe, expect, it, vi } from "vitest";
import { createExplainCache, type ExplainKept } from "../src/state/explain";

function memoryKept(): ExplainKept & { held: Map<string, string> } {
  const held = new Map<string, string>();
  return {
    held,
    read: (c, k) => held.get(`${c}/${k}`),
    write: (c, k, t) => { held.set(`${c}/${k}`, t); },
  };
}

describe("an Explain cache with kept answers", () => {
  it("answers a kept answer without asking", async () => {
    const kept = memoryKept();
    kept.held.set("c1/card:a", "Kept words");
    const ask = vi.fn(() => Promise.resolve("new"));
    const cache = createExplainCache(ask, 10, kept);
    expect(cache.get("c1", "card:a")).toEqual({ state: "done", text: "Kept words" });
    await cache.explain("c1", "card:a", () => "card");
    expect(ask).not.toHaveBeenCalled();
  });

  it("keeps a new answer, never a failure", async () => {
    const kept = memoryKept();
    const cache = createExplainCache((_c, card) => (card === "bad" ? Promise.reject(new Error("no")) : Promise.resolve("Plain words")), 10, kept);
    await cache.explain("c1", "card:a", () => "good");
    await cache.explain("c1", "card:b", () => "bad");
    expect([...kept.held]).toEqual([["c1/card:a", "Plain words"]]);
    expect(cache.get("c1", "card:b")?.state).toBe("failed");
  });
});
