import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { OutsideSession } from "@bindings/OutsideSession";
import type { PlanUsage } from "@bindings/PlanUsage";
import { describe, expect, it } from "vitest";
import {
  costEstimated, defaultProvider, demoNotice, formatDuration, formatReset, kindOf, liveSession, namedModel, noticeLine, planParts, ranLine,
  readableModelId,
} from "../src/state/outside";
import { pt, ptParts } from "../src/state/providerStrings";

const EN = "en-US";
const model = (id: string) => ({ id, label: id, takesEffort: false, takesImages: false, defaultEffort: null });
const demoOnly: ChoiceOptions = {
  agents: [],
  providers: [{
    id: "demo", label: "Demo", kind: "demo", reason: "no ANTHROPIC_API_KEY and no usable claude (not found)",
    defaultModel: "demo", models: [model("demo")],
  }],
};
const claudeFirst: ChoiceOptions = {
  agents: [],
  providers: [
    {
      id: "claude-code", label: "Claude Code", kind: "outside-agent", reason: "claude 2.1.319 at C:\\claude.exe, signed in (claude.ai)",
      defaultModel: "default", models: [model("default"), model("opus")],
    },
    { id: "demo", label: "Demo", kind: "demo", reason: null, defaultModel: "demo", models: [model("demo")] },
  ],
};

const session = (over: Partial<OutsideSession> = {}): OutsideSession => ({
  provider: "claude-code", sessionId: "6f1c…", model: "claude-opus-5-5", synced: null, plan: null, planMicros: 0, planCostMicros: 0, notice: null, ...over,
});

describe("kinds", () => {
  it("reads the kind offered, and guesses by id only while the options are unknown", () => {
    expect(kindOf(claudeFirst, "claude-code")).toBe("outside-agent");
    expect(kindOf(claudeFirst, "demo")).toBe("demo");
    expect(kindOf(null, "demo")).toBe("demo");
    expect(kindOf(null, "claude-code")).toBe("outside-agent");
    expect(kindOf(null, "anthropic")).toBe("api");
  });
  it("takes the provider with a reason as the default, else the first", () => {
    expect(defaultProvider(claudeFirst)?.id).toBe("claude-code");
    expect(defaultProvider({ agents: [], providers: claudeFirst.providers.map((p) => ({ ...p, reason: null })) })?.id).toBe("claude-code");
    expect(defaultProvider(null)).toBeUndefined();
  });
});

describe("the demo strip", () => {
  it("says why the demo is the default and how to get a real provider", () => {
    expect(demoNotice(demoOnly, "demo")).toEqual({ reason: "no ANTHROPIC_API_KEY and no usable claude (not found)", isDefault: true });
  });
  it("on a demo chosen beside a real default, points at the chip instead", () => {
    expect(demoNotice(claudeFirst, "demo")).toEqual({ reason: null, isDefault: false });
  });
  it("draws nothing for a real provider", () => {
    expect(demoNotice(claudeFirst, "claude-code")).toBeNull();
    expect(demoNotice(null, "anthropic")).toBeNull();
  });
  it("announces the demo while the options load", () => {
    expect(demoNotice(null, "demo")).toEqual({ reason: null, isDefault: true });
  });
});

describe("the model and notice lines", () => {
  it("names the model Claude Code ran by its label, never its id", () => {
    expect(ranLine(claudeFirst, { provider: "claude-code", outsideSession: session() })).toBe("Claude Code ran Opus 5.5");
  });
  it("labels a model its own provider offers, then one another provider offers, then the id made readable", () => {
    const withApi: ChoiceOptions = {
      agents: [],
      providers: [
        ...claudeFirst.providers,
        { id: "anthropic", label: "Anthropic", kind: "api", reason: null, defaultModel: "x", models: [{ ...model("claude-opus-5-5"), label: "Claude Opus 5.5" }] },
      ],
    };
    expect(namedModel(withApi, "claude-code", "opus")).toBe("opus");
    expect(namedModel(withApi, "claude-code", "claude-opus-5-5")).toBe("Claude Opus 5.5");
    expect(namedModel(null, "demo", "demo")).toBe("demo");
    expect(readableModelId("claude-sonnet-4-5-20250929")).toBe("Sonnet 4.5");
    expect(readableModelId("claude-3-5-haiku")).toBe("3.5 Haiku");
    expect(readableModelId("gpt-5")).toBe("gpt-5");
  });
  it("says nothing before the agent named its model, or after a move to another provider", () => {
    expect(ranLine(claudeFirst, { provider: "claude-code", outsideSession: session({ model: null }) })).toBeNull();
    expect(ranLine(claudeFirst, { provider: "claude-code" })).toBeNull();
    expect(ranLine(claudeFirst, { provider: "anthropic", outsideSession: session() })).toBeNull();
    expect(liveSession({ provider: "anthropic", outsideSession: session() })).toBeNull();
  });
  it("shows the notice while it is set, not a blank one", () => {
    const notice = "Claude Code is retrying: overloaded (attempt 2 of 10)";
    expect(noticeLine({ provider: "claude-code", outsideSession: session({ notice }) })).toBe(notice);
    expect(noticeLine({ provider: "claude-code", outsideSession: session({ notice: "  " }) })).toBeNull();
    expect(noticeLine({ provider: "claude-code", outsideSession: session() })).toBeNull();
  });
});

describe("est.", () => {
  it("marks an outside agent's cost, and one an outside agent ran part of", () => {
    expect(costEstimated(claudeFirst, { provider: "claude-code" })).toBe(true);
    expect(costEstimated(claudeFirst, { provider: "anthropic", outsideSession: session() })).toBe(true);
    expect(costEstimated(claudeFirst, { provider: "demo" })).toBe(false);
    expect(costEstimated(null, { provider: "anthropic" })).toBe(false);
  });
});

describe("the plan line", () => {
  const now = new Date(2026, 10, 18, 14, 0, 0).getTime();
  const at = (h: number, m: number, dayOffset = 0) => new Date(2026, 10, 18 + dayOffset, h, m).getTime() / 1000;
  const plan = (over: Partial<PlanUsage> = {}): PlanUsage => ({
    status: "allowed", limitType: null, resetsAt: null,
    fiveHour: { utilization: 0.53, resetsAt: at(18, 30) }, sevenDay: { utilization: 0.151, resetsAt: at(9, 0, 3) },
    usingOverage: false, ...over,
  });
  const clock = (s: number) => formatReset(s, now, EN);

  it("gives both windows with their resets", () => {
    expect(planParts(plan(), now, EN)).toEqual([`5-hour window 53%, resets ${clock(at(18, 30))}`, `7-day 15%, resets ${clock(at(9, 0, 3))}`]);
  });
  it("names the clock today and the weekday later in the week", () => {
    expect(clock(at(18, 30))).not.toMatch(/[A-Za-z]{3}/);
    expect(clock(at(9, 0, 3))).toMatch(/[A-Za-z]{3}/);
  });
  it("adds a reached limit first, and overage last", () => {
    const parts = planParts(plan({ status: "rejected", limitType: "five_hour", resetsAt: at(18, 30), usingOverage: true }), now, EN);
    expect(parts[0]).toBe(`limit reached until ${clock(at(18, 30))}`);
    expect(parts.at(-1)).toBe("paid extra usage in use");
  });
  it("does not show a window's usage after it has reset", () => {
    expect(planParts(plan({ fiveHour: { utilization: 0.9, resetsAt: at(13, 0) }, sevenDay: null }), now, EN))
      .toEqual(["5-hour window reset since the last report"]);
  });
  it("clamps a share outside 0 to 1 and takes a window with no reset time", () => {
    expect(planParts(plan({ fiveHour: { utilization: 1.4, resetsAt: null }, sevenDay: null }), now, EN)).toEqual(["5-hour window 100%"]);
  });
});

describe("waits", () => {
  it("reads in the two largest units", () => {
    expect(formatDuration(45, EN)).toBe("45 sec");
    expect(formatDuration(725, EN)).toBe("12 min 5 sec");
    expect(formatDuration(4 * 3600 + 12 * 60 + 30, EN)).toBe("4 hr 12 min");
    expect(formatDuration(2 * 86_400 + 3 * 3600, EN)).toBe("2 days 3 hr");
    expect(formatDuration(3600, EN)).toBe("1 hr");
    expect(formatDuration(0, EN)).toBe("0 sec");
  });
});

describe("strings", () => {
  it("cuts a sentence at its placeholders and fills them", () => {
    // No command, no variable: one link to Settings' Providers page.
    expect(ptParts("demo.connect")).toEqual(["Connect one in ", { name: "settings" }, "."]);
    expect(pt("ran", { provider: "Claude Code", model: "haiku" })).toBe("Claude Code ran haiku");
  });
});
