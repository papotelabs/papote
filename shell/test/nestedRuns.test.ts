import { describe, expect, it } from "vitest";
import type { Turn } from "@bindings/Turn";
import { nestedRunsOf } from "../src/state/nestedRuns";

const turn = (id: string, parent?: { turn: string; agent: string }): Turn => ({
  id,
  conversationId: "c_1",
  status: "completed",
  steps: 1,
  stepAllowance: 100,
  costMicros: 0,
  costAllowanceMicros: 5_000_000,
  interrupted: false,
  startedAt: 1,
  ...(parent ? { parent: { turn: parent.turn, toolCall: `call_${id}`, agent: parent.agent } } : {}),
});

describe("the nested runs of a conversation", () => {
  it("names who runs each, who called it, and how deep it is", () => {
    const turns = {
      r_top: turn("r_top"),
      r_one: turn("r_one", { turn: "r_top", agent: "reviewer" }),
      r_two: turn("r_two", { turn: "r_one", agent: "mockups.designer" }),
    };
    const runs = nestedRunsOf(turns, "assistant");
    expect(runs.has("r_top")).toBe(false);
    expect(runs.get("r_one")).toEqual({ agent: "reviewer", caller: "assistant", depth: 1 });
    expect(runs.get("r_two")).toEqual({ agent: "mockups.designer", caller: "reviewer", depth: 2 });
  });

  it("counts a caller not loaded yet as a top turn", () => {
    const runs = nestedRunsOf({ r_one: turn("r_one", { turn: "r_gone", agent: "reviewer" }) }, "assistant");
    expect(runs.get("r_one")).toEqual({ agent: "reviewer", caller: "assistant", depth: 1 });
  });

  it("is empty without nested runs", () => {
    expect(nestedRunsOf({ r_top: turn("r_top"), r_none: undefined }, "assistant").size).toBe(0);
  });
});
