// The agent-call card: the state its line shows, its figures, and folding a nested run's messages.

import type { Turn } from "@bindings/Turn";
import { beforeEach, describe, expect, it } from "vitest";
import {
  agentCallFigures,
  agentCallNeedsYou,
  agentCallState,
  firstLine,
  hiddenByFold,
  isFolded,
  isLive,
  savedEnd,
  toggleFold,
} from "../src/state/agentCall";
import { formatDuration } from "../src/state/outside";

function turn(over: Partial<Turn> = {}): Turn {
  return {
    id: "t_run",
    conversationId: "c_1",
    status: "running",
    steps: 1,
    stepAllowance: 100,
    costMicros: 210_000,
    costAllowanceMicros: 5_000_000,
    interrupted: false,
    startedAt: 1_000_000,
    ...over,
  };
}

describe("agentCallState", () => {
  it("reads the live turn", () => {
    for (const status of ["running", "waiting", "completed", "stopped"] as const) {
      expect(agentCallState(null, turn({ status }))).toBe(status);
    }
  });
  it("prefers the saved outcome over the turn", () => {
    expect(agentCallState({ outcome: "interrupted" }, turn({ status: "running" }))).toBe("interrupted");
    expect(agentCallState({ outcome: "completed" }, undefined)).toBe("completed");
  });
  it("counts a run not (yet) in turns as running", () => { expect(agentCallState(null, undefined)).toBe("running"); });
  it("ignores another card's outcome shape", () => {
    expect(savedEnd({ choice: "stopped" } as never)).toBeNull();
    expect(savedEnd(null)).toBeNull();
  });
  it("is live while running or waiting only", () => {
    expect(["running", "waiting", "completed", "stopped", "interrupted"].map((s) => isLive(s as never))).toEqual([true, true, false, false, false]);
  });
});

describe("agentCallNeedsYou", () => {
  it("never counts a null status, only a pending one", () => {
    expect(agentCallNeedsYou({ status: null })).toBe(false);
    expect(agentCallNeedsYou({ status: "pending" })).toBe(true);
  });
});

describe("firstLine", () => {
  it("is the task's first line, skipping blanks", () => {
    expect(firstLine("Run the tests\nthen report")).toBe("Run the tests");
    expect(firstLine("\r\n  Check it  \r\nmore")).toBe("Check it");
    expect(firstLine("")).toBe("");
  });
});

describe("agentCallFigures", () => {
  it("has none without a turn", () => { expect(agentCallFigures(undefined, 0)).toBeNull(); });
  it("takes cost and duration from an ended turn", () => {
    const f = agentCallFigures(turn({ endedAt: 1_065_000, status: "completed" }), 9_999_999);
    expect(f?.cost).toBe("$0.21");
    expect(f?.duration).toBe(formatDuration(65));
  });
  it("shows a turn on a plan as its share of the 5-hour window, not its dollar estimate", () => {
    expect(agentCallFigures(turn({ planMicros: 5_000_000 }), 1_012_000)?.cost).toBe("5 %");
  });
  it("counts a live turn up to now", () => {
    expect(agentCallFigures(turn(), 1_012_000)?.duration).toBe(formatDuration(12));
  });
});

describe("folding a run", () => {
  beforeEach(() => { if (isFolded("t_run")) toggleFold("t_run"); });
  it("is open by default, and toggles", () => {
    expect(isFolded("t_run")).toBe(false);
    toggleFold("t_run");
    expect(isFolded("t_run")).toBe(true);
    toggleFold("t_run");
    expect(isFolded("t_run")).toBe(false);
  });
  it("hides a folded run's items, but never one that waits for an answer", () => {
    toggleFold("t_run");
    expect(hiddenByFold("t_run", false)).toBe(true);
    expect(hiddenByFold("t_run", true)).toBe(false);
    expect(hiddenByFold("t_other", false)).toBe(false);
    expect(hiddenByFold(undefined, false)).toBe(false);
  });
});
