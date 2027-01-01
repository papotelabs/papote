// A subscription's cost as a share of the plan's 5-hour window: the percent, a turn's and a
// conversation's text, and the unit of the open conversation's cap.

import type { OutsideSession } from "@bindings/OutsideSession";
import { describe, expect, it } from "vitest";
import { capUnitOf, conversationCostText, formatPlanPercent, onPlan, turnCostText } from "../src/state/planCost";

function session(over: Partial<OutsideSession> = {}): OutsideSession {
  return { provider: "claude-code", sessionId: "s", model: null, synced: null, plan: null, planMicros: 0, planCostMicros: 0, notice: null, ...over };
}

describe("formatPlanPercent", () => {
  it("writes a percent, a decimal under 10, whole above, and never 0 for something used", () => {
    expect(formatPlanPercent(5_000_000)).toBe("5 %");
    expect(formatPlanPercent(2_500_000)).toBe("2.5 %");
    expect(formatPlanPercent(12_400_000)).toBe("12 %");
    expect(formatPlanPercent(40_000)).toBe("<0.1 %");
    expect(formatPlanPercent(0)).toBe("0 %");
    expect(formatPlanPercent(-3)).toBe("0 %");
  });
});

describe("turnCostText", () => {
  it("is the share of the window on a plan, never its dollar estimate, else the dollars", () => {
    expect(turnCostText({ costMicros: 9_000_000, planMicros: 5_000_000 })).toBe("5 %");
    expect(turnCostText({ costMicros: 120_000 })).toBe("$0.12");
  });
});

describe("conversationCostText", () => {
  it("is dollars for a conversation with no plan turn", () => {
    expect(conversationCostText({ costMicros: 120_000 })).toBe("$0.12");
    expect(conversationCostText({ costMicros: 120_000, outsideSession: session() })).toBe("$0.12");
  });

  it("is the percent alone when the plan turns are all it ran", () => {
    expect(conversationCostText({ costMicros: 9_000_000, outsideSession: session({ planMicros: 5_000_000, planCostMicros: 9_000_000 }) })).toBe("5 %");
  });

  it("keeps the dollars it spent beside the percent, never adding them", () => {
    expect(conversationCostText({ costMicros: 9_500_000, outsideSession: session({ planMicros: 5_000_000, planCostMicros: 9_000_000 }) })).toBe("5 % · $0.50");
  });
});

describe("the unit of the cap", () => {
  it("knows a conversation is on a plan by its session's share or its 5-hour reading", () => {
    expect(onPlan({})).toBe(false);
    expect(onPlan({ outsideSession: session() })).toBe(false);
    expect(onPlan({ outsideSession: session({ planMicros: 1 }) })).toBe(true);
    expect(onPlan({ outsideSession: session({ planCostMicros: 1 }) })).toBe(true);
    expect(onPlan({ outsideSession: session({ plan: { status: "allowed", fiveHour: { utilization: 0.1, resetsAt: null }, sevenDay: null, resetsAt: null, usingOverage: false } as OutsideSession["plan"] }) })).toBe(true);
  });

  it("is the plan's percent on a plan, dollars on a pay-per-token provider, both when not known", () => {
    expect(capUnitOf(undefined, true)).toBe("both");
    expect(capUnitOf({ outsideSession: session({ planMicros: 1 }) }, false)).toBe("plan-percent");
    expect(capUnitOf({}, true)).toBe("usd");
    expect(capUnitOf({}, false)).toBe("both");
  });
});
