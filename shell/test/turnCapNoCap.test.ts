// @vitest-environment jsdom
// 0 is no cap for the per-turn limits: the status bar's line, the budget-paused card's source line
// and the Settings workspace picker's rows never say "0 steps" or "$0.00".

import { describe, expect, it } from "vitest";
import { capSource } from "../src/ui/cards/BudgetPausedCard";
import { capsDetail } from "../src/ui/settings/WorkspaceScope";
import { capCostText, capStatusText, capStepsText } from "../src/ui/settings/turnCapText";

describe("the status bar's per-turn cap", () => {
  it("names both limits when both cap", () => {
    expect(capStatusText({ maxStepsPerTurn: 100, maxCostPerTurn: 5 })).toBe("Per-turn cap: 100 steps · $5.00");
    expect(capStatusText({ maxStepsPerTurn: 1, maxCostPerTurn: 0.25 })).toBe("Per-turn cap: 1 step · $0.25");
  });

  it("says no limit for the one at 0, and unlimited for both", () => {
    expect(capStatusText({ maxStepsPerTurn: 40, maxCostPerTurn: 0 })).toBe("Per-turn cap: 40 steps · no cost limit");
    expect(capStatusText({ maxStepsPerTurn: 0, maxCostPerTurn: 3 })).toBe("Per-turn cap: no step limit · $3.00");
    expect(capStatusText({ maxStepsPerTurn: 0, maxCostPerTurn: 0 })).toBe("Per-turn cap: unlimited");
    expect(capStepsText(0)).toBe("no step limit");
    expect(capCostText(0)).toBe("no cost limit");
  });
});

describe("the budget-paused card's source line", () => {
  it("names only the limits that cap", () => {
    expect(capSource({ maxStepsPerTurn: 100, maxCostPerTurn: 5 })).toBe("From Settings › Workspace › Limits › Per-turn cap: 100 steps or $5.00 per turn, nested agents included.");
    expect(capSource({ maxStepsPerTurn: 0, maxCostPerTurn: 5 })).toBe("From Settings › Workspace › Limits › Per-turn cap: $5.00 per turn, nested agents included.");
    expect(capSource({ maxStepsPerTurn: 40, maxCostPerTurn: 0 })).toBe("From Settings › Workspace › Limits › Per-turn cap: 40 steps per turn, nested agents included.");
  });

  it("says the cap was lifted when both are 0", () => {
    const text = capSource({ maxStepsPerTurn: 0, maxCostPerTurn: 0 });
    expect(text).toContain("now sets no cap");
    expect(text).not.toContain("0 steps");
    expect(text).not.toContain("$0.00");
  });
});

describe("the Settings workspace picker's rows", () => {
  it("say each workspace's cap, 0 as no cap", () => {
    expect(capsDetail({ maxStepsPerTurn: 100, maxCostPerTurn: 5 })).toBe("100 steps · $5.00 per turn");
    expect(capsDetail({ maxStepsPerTurn: 1, maxCostPerTurn: 0 })).toBe("1 step per turn");
    expect(capsDetail({ maxStepsPerTurn: 0, maxCostPerTurn: 2 })).toBe("$2.00 per turn");
    expect(capsDetail({ maxStepsPerTurn: 0, maxCostPerTurn: 0 })).toBe("No per-turn cap");
  });
});
