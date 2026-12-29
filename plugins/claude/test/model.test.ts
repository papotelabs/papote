// What the views work out before drawing: the quota's meters (percent, reset, a past reset,
// missing windows, a model's week), durations and ages, the panel's service filter, the CLI's
// state, and the checks of what the backend answers.

import { overallText } from "@papote/plugin/provider";
import { describe, expect, it } from "vitest";
import { cliOf, isCli, isStatusRead, refreshMinutesOf, type PlanUsage } from "../shared/types.ts";
import {
  cliState, columnsOf, meterFigure, meterName, meterReset, meters, planName, troubled, untilText,
} from "../views/model.ts";
import { strings } from "../views/strings.ts";

const s = strings("en");
/** Local time: the day a reset falls on is the person's calendar day. */
const NOW = new Date(2026, 10, 21, 14, 30).getTime();
const inSec = (ms: number) => Math.floor((NOW + ms) / 1000);
const MIN = 60_000;
const HOUR = 60 * MIN;

const plan = (over: Partial<PlanUsage> = {}): PlanUsage => ({
  status: "allowed", limitType: null, resetsAt: null, usingOverage: false,
  fiveHour: { utilization: 0.34, resetsAt: inSec(2 * HOUR + 10 * MIN) },
  sevenDay: { utilization: 0.41, resetsAt: inSec(66 * HOUR) },
  reportedAt: NOW - 3 * MIN,
  ...over,
});

describe("the quota's meters", () => {
  it("gives both windows, five hours first, with their percent and reset", () => {
    const [five, seven] = meters(plan(), NOW);
    expect(five).toMatchObject({ key: "fiveHour", share: 0.34, reset: false, near: false, tone: "neutral" });
    expect(meterName(five!, s)).toBe("Five hours");
    expect(meterFigure(five!, s)).toBe("34% used");
    expect(meterReset(five!, s, NOW, false)).toBe("Resets in 2h 10m");
    expect(meterName(seven!, s)).toBe("Seven days, all models");
    expect(meterName(seven!, s, true)).toBe("Seven days");
    expect(meterReset(seven!, s, NOW, false)).toBe("Resets in 2d 18h");
  });

  it("names the time of a reset, the day too when it is not within the day", () => {
    const [five, seven] = meters(plan(), NOW);
    expect(meterReset(five!, s, NOW, true)).toBe(`Resets in 2h 10m · ${s.time(five!.resetsAt!)}`);
    expect(meterReset(seven!, s, NOW, true)).toBe(`Resets in 2d 18h · ${s.dayTime(seven!.resetsAt!)}`);
  });

  it("names the day for a reset after midnight, even a few hours away, and not for one late the same day", () => {
    const at = (day: number, h: number, m: number) => new Date(2026, 10, day, h, m).getTime();
    const resetAt = (now: number, resetsAt: number) =>
      meterReset(meters(plan({ fiveHour: { utilization: 0.2, resetsAt: Math.floor(resetsAt / 1000) } }), now)[0]!, s, now, true);
    const tomorrow = at(22, 2, 10);
    expect(resetAt(at(21, 23, 0), tomorrow)).toContain(s.dayTime(tomorrow));
    const late = at(21, 23, 30);
    expect(resetAt(at(21, 0, 30), late)).toContain(s.time(late));
    expect(resetAt(at(21, 0, 30), late)).not.toContain(s.dayTime(late));
  });

  it("says Reset for a window whose reset is past, in place of the percentage", () => {
    const [five] = meters(plan({ fiveHour: { utilization: 0.97, resetsAt: inSec(-5 * MIN) } }), NOW);
    expect(five).toMatchObject({ reset: true, near: false, tone: "neutral" });
    expect(meterFigure(five!, s)).toBe("Reset");
    expect(meterReset(five!, s, NOW, true)).toContain("Reset at");
  });

  it("marks a window near its limit in words, and a high one in warning", () => {
    const [five, seven] = meters(plan({ fiveHour: { utilization: 0.92, resetsAt: inSec(48 * MIN) }, sevenDay: { utilization: 0.78, resetsAt: null } }), NOW);
    expect(five).toMatchObject({ near: true, tone: "danger" });
    expect(meterFigure(five!, s)).toBe("! 92% used");
    expect(meterReset(five!, s, NOW, false)).toBe("Near the limit · Resets in 48m");
    expect(seven).toMatchObject({ near: false, tone: "warning", resetsAt: null });
    expect(meterReset(seven!, s, NOW, false)).toBe("");
  });

  it("leaves out a missing window or one that is not a window, and keeps a share within 0 and 1", () => {
    expect(meters(plan({ fiveHour: null, sevenDay: null }), NOW)).toEqual([]);
    const odd = { ...plan(), sevenDay: { utilization: "high" } } as unknown as PlanUsage;
    expect(meters(odd, NOW).map((m) => m.key)).toEqual(["fiveHour"]);
    expect(meters(plan({ fiveHour: { utilization: 1.4, resetsAt: null } }), NOW)[0]?.share).toBe(1);
  });

  it("adds each model's week the report has, by name, after the two windows", () => {
    expect(meters(plan(), NOW).map((m) => m.key)).toEqual(["fiveHour", "sevenDay"]);
    const withModels = plan({ models: {
      opus: { utilization: 0.22, resetsAt: null },
      fable: { utilization: 0.93, resetsAt: inSec(30 * HOUR) },
    } });
    const list = meters(withModels, NOW);
    expect(list.map((m) => m.key)).toEqual(["fiveHour", "sevenDay", "model:Fable", "model:Opus"]);
    expect(list[2]).toMatchObject({ share: 0.93, near: true, tone: "danger" });
    expect(meterName(list[2]!, s)).toBe("Seven days, Fable");
  });

  it("adds the seven days with extra usage after seven days, before the models", () => {
    const list = meters(plan({
      sevenDayOverage: { utilization: 0.12, resetsAt: inSec(66 * HOUR) },
      models: { fable: { utilization: 0.3, resetsAt: null } },
    }), NOW);
    expect(list.map((m) => m.key)).toEqual(["fiveHour", "sevenDay", "sevenDayOverage", "model:Fable"]);
    expect(list[2]).toMatchObject({ share: 0.12 });
    expect(meterName(list[2]!, s)).toBe("Seven days, with extra usage");
  });

  it("draws an older report's overage_included model as the extra-usage window, not a model", () => {
    const list = meters(plan({ models: {
      overage_included: { utilization: 0.55, resetsAt: null },
      fable: { utilization: 0.3, resetsAt: null },
    } }), NOW);
    expect(list.map((m) => m.key)).toEqual(["fiveHour", "sevenDay", "sevenDayOverage", "model:Fable"]);
    expect(list.map((m) => m.key)).not.toContain("model:Overage included");
    expect(list[2]).toMatchObject({ share: 0.55 });
  });

  it("prefers sevenDayOverage to an older report's overage_included", () => {
    const list = meters(plan({
      sevenDayOverage: { utilization: 0.12, resetsAt: null },
      models: { overage_included: { utilization: 0.55, resetsAt: null } },
    }), NOW);
    expect(list.map((m) => m.key)).toEqual(["fiveHour", "sevenDay", "sevenDayOverage"]);
    expect(list[2]).toMatchObject({ share: 0.12 });
  });

  it("leaves out a model's entry that is not a window", () => {
    const odd = { ...plan(), models: { fable: { utilization: "high" }, "": { utilization: 0.1 } } } as unknown as PlanUsage;
    expect(meters(odd, NOW).map((m) => m.key)).toEqual(["fiveHour", "sevenDay"]);
    const notAMap = { ...plan(), models: [{ utilization: 0.1 }] } as unknown as PlanUsage;
    expect(meters(notAMap, NOW).map((m) => m.key)).toEqual(["fiveHour", "sevenDay"]);
  });
});

describe("durations and ages", () => {
  it("writes a span to come in its largest two units", () => {
    expect(untilText(30_000, s)).toBe("less than a minute");
    expect(untilText(48 * MIN, s)).toBe("48m");
    expect(untilText(2 * HOUR + 10 * MIN, s)).toBe("2h 10m");
    expect(untilText(66 * HOUR, s)).toBe("2d 18h");
    expect(untilText(-HOUR, s)).toBe("less than a minute");
  });

  it("says how long ago a report came", () => {
    expect(s.ago(NOW - 10_000, NOW)).toBe("just now");
    expect(s.ago(NOW - 3 * MIN, NOW)).toBe("3 min. ago");
    expect(s.ago(NOW - 7 * HOUR, NOW)).toBe("7 hr. ago");
    expect(s.ago(NOW - 50 * HOUR, NOW)).toBe("2 days ago");
    expect(s.t("asOf", { age: s.ago(NOW - 3 * MIN, NOW) })).toBe("As of the last Claude Code turn, 3 min. ago");
  });
});

describe("the panel's service filter", () => {
  const services = [
    { name: "claude.ai", status: "operational" },
    { name: "Claude API", status: "degraded_performance" },
    { name: "Claude Code", status: "major_outage" },
    { name: "platform.claude.com", status: "under_maintenance" },
  ];

  it("lists only the services that are not operational, in the page's order", () => {
    expect(troubled(services).map((x) => x.name)).toEqual(["Claude API", "Claude Code", "platform.claude.com"]);
    expect(troubled(services.slice(0, 1))).toEqual([]);
  });

  it("says All systems operational when nothing is wrong, else the page's words", () => {
    expect(overallText("none", "All Systems Operational", s.t("allOk"))).toBe("All systems operational");
    expect(overallText("minor", "Partially Degraded Service", s.t("allOk"))).toBe("Partially Degraded Service");
  });

  it("reads the panel's columns from the context, 2 when it says none", () => {
    expect(columnsOf({ columns: 1 })).toBe(1);
    expect(columnsOf({ columns: 4 })).toBe(4);
    expect(columnsOf({ columns: 9 })).toBe(2);
    expect(columnsOf(null)).toBe(2);
  });
});

describe("Claude Code's state and the checks", () => {
  const cli = { found: true, path: "c", version: "2.1.319", signedIn: true, signInMethod: "claude.ai", subscription: "max", email: "a@b.c", orgName: "Acme", problem: null, configDir: null, detectedAt: 1 };

  it("tells not installed, not signed in, a problem and ready apart", () => {
    expect(cliState(cli)).toBe("ready");
    expect(cliState({ ...cli, found: false })).toBe("missing");
    expect(cliState({ ...cli, signedIn: false })).toBe("signedOut");
    expect(cliState({ ...cli, problem: "is older than 2.1.358" })).toBe("problem");
    expect(planName("max")).toBe("Max");
    expect(planName(" ")).toBeNull();
  });

  it("checks what the backend answers before it is drawn", () => {
    expect(isCli(cli)).toBe(true);
    expect(isCli({ found: "yes" })).toBe(false);
    expect(isCli({ ...cli, email: 3 })).toBe(false);
    const { email: _email, orgName: _org, ...older } = cli;
    expect(cliOf(older)).toEqual({ ...cli, email: null, orgName: null });
    expect(cliOf(cli)).toEqual(cli);
    expect(cliOf({ found: "yes" })).toBeUndefined();
    expect(isStatusRead({ readAt: 1, status: { indicator: "none", description: "", url: "https://x", updatedAt: null, components: [], incidents: [] } })).toBe(true);
    expect(isStatusRead({ readAt: 1, status: { indicator: "none", components: [{}] } })).toBe(false);
    expect(refreshMinutesOf({ refreshMinutes: 12 })).toBe(12);
    expect(refreshMinutesOf({ refreshMinutes: 0 })).toBeNull();
  });
});
