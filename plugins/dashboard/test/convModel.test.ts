// The conversation panels' pure part: the answer checked, what each panel asks, the rows it
// shows, the Spend panel's sums, the tag kept and dollars written.

import { describe, expect, it } from "vitest";
import { asConversationList, dayStart, normalTag, panelTag, paramsOf, queryKey, rowsOf, spendBy, spendOf, weekStart, type ConvList, type Listed } from "../views/convModel.ts";
import { spentText, turnWords, whyWaits } from "../views/convViews.ts";
import { words } from "../views/strings.ts";

/** Wednesday 16 December 2026, 15:00 local time. */
const NOW = new Date(2026, 11, 16, 15, 0, 0).getTime();
const HOUR = 3_600_000;
const DAY = 24 * HOUR;

function row(id: string, more: Partial<Listed> = {}): Listed {
  return { id, title: `T ${id}`, state: "working", tags: [], agent: "assistant", lastActiveAt: NOW, costMicros: 0, ...more };
}

function list(rows: Listed[], total = rows.length): ConvList {
  return { conversations: rows, total, caps: { maxStepsPerTurn: 40, maxCostPerTurn: 2.5 } };
}

describe("the answer, checked", () => {
  it("keeps the rows of the shape, with what they lack as empty, and refuses what is no list", () => {
    expect(asConversationList(null)).toBeNull();
    expect(asConversationList({ conversations: "no" })).toBeNull();
    const checked = asConversationList({
      conversations: [
        { id: "c_1", title: "One", state: "needs-you", tags: ["a", 3], agent: "assistant", lastActiveAt: 5, costMicros: 10, waitingOn: "question", turn: { status: "waiting", steps: 3, stepAllowance: 40, costMicros: 7, costAllowanceMicros: 9 } },
        { id: "c_2", state: "working", turn: { status: "running", steps: -1 }, spend: [{ startedAt: 1, costMicros: 2 }, "x"], waitingOn: "nap" },
        { id: "", state: "done" },
        { id: "c_4", state: "asleep" },
        "garbage",
      ],
      total: 1,
      caps: { maxStepsPerTurn: 40, maxCostPerTurn: "a lot" },
    });
    expect(checked?.conversations.map((c) => c.id)).toEqual(["c_1", "c_2"]);
    expect(checked?.conversations[0]).toMatchObject({ tags: ["a"], waitingOn: "question", turn: { running: false, steps: 3, stepAllowance: 40 } });
    expect(checked?.conversations[1]).toEqual({ id: "c_2", title: "", state: "working", tags: [], agent: "", lastActiveAt: 0, costMicros: 0, turn: { running: true, steps: 0, stepAllowance: 0, costMicros: 0, costAllowanceMicros: 0 }, spend: [{ startedAt: 1, costMicros: 2 }] });
    // A total under the rows kept is the rows' count; a cap that is no number is no cap.
    expect(checked?.total).toBe(2);
    expect(checked?.caps).toEqual({ maxStepsPerTurn: 40, maxCostPerTurn: 0 });
  });
});

describe("what each panel asks", () => {
  it("asks by state, by tag, or since the start of the last 7 days", () => {
    expect(paramsOf("needs-you", {}, NOW)).toEqual({ states: ["needs-you", "your-turn"], limit: 50 });
    expect(paramsOf("working", {}, NOW)).toEqual({ states: ["working"], limit: 50 });
    expect(paramsOf("spend", {}, NOW)).toEqual({ since: new Date(2026, 11, 10).getTime(), limit: 200 });
    expect(paramsOf("by-tag", {}, NOW)).toBeNull();
    expect(paramsOf("by-tag", { tag: " PR  Ready " }, NOW)).toEqual({ tag: "pr-ready", states: ["needs-you", "your-turn", "working"], limit: 50 });
    expect(queryKey("by-tag", { tag: "PR ready" })).toBe("by-tag:pr-ready");
    expect(queryKey("spend", { by: "agent" })).toBe("spend");
  });

  it("reads the settings strictly, and keeps a tag as the core does", () => {
    expect(spendBy({ by: "agent" })).toBe("agent");
    expect(spendBy({ by: "planet" })).toBe("conversation");
    expect(panelTag({ tag: 4 })).toBe("");
    expect(normalTag("  Git:PR   Ready ")).toBe("git:pr-ready");
    expect(normalTag("x".repeat(80))).toHaveLength(64);
    expect(dayStart(NOW)).toBe(new Date(2026, 11, 16).getTime());
    expect(weekStart(NOW)).toBe(new Date(2026, 11, 10).getTime());
  });
});

describe("the rows shown", () => {
  it("shows the last active first, eight at most, and counts the rest, those past the limit too", () => {
    const rows = Array.from({ length: 10 }, (_, i) => row(`c_${i}`, { lastActiveAt: NOW - i * HOUR }));
    const shown = rowsOf(list([...rows].reverse(), 13), () => true);
    expect(shown.rows.map((r) => r.id)).toEqual(["c_0", "c_1", "c_2", "c_3", "c_4", "c_5", "c_6", "c_7"]);
    expect(shown.more).toBe(5);
    expect(rowsOf(list(rows), (c) => c.id === "c_9")).toEqual({ rows: [rows[9]], more: 0 });
  });

  it("says why a conversation waits", () => {
    const w = words("en");
    expect(w.t(whyWaits(row("a", { state: "your-turn" })).word)).toBe("Your turn");
    expect(w.t(whyWaits(row("a", { state: "needs-you", waitingOn: "approval" })).word)).toBe("Waits for an approval");
    expect(w.t(whyWaits(row("a", { state: "needs-you", waitingOn: "cap" })).word)).toBe("Paused at its cap");
    expect(w.t(whyWaits(row("a", { state: "needs-you" })).word)).toBe("Needs you");
    expect(w.t(whyWaits(row("a", { state: "interrupted" })).word)).toBe("Interrupted");
  });
});

describe("the spend", () => {
  const spent = list(
    [
      row("c_a", { title: "A", agent: "assistant", spend: [{ startedAt: NOW - 3 * DAY, costMicros: 1_000_000 }, { startedAt: NOW - HOUR, costMicros: 250_000 }] }),
      row("c_b", { title: "B", agent: "rust.writer", spend: [{ startedAt: NOW - 2 * HOUR, costMicros: 2_000_000 }] }),
      row("c_c", { title: "", agent: "assistant", spend: [{ startedAt: NOW - 5 * DAY, costMicros: 40_000 }] }),
      row("c_d", { spend: [] }),
      ...["e", "f", "g", "h"].map((x, i) => row(`c_${x}`, { agent: "assistant", spend: [{ startedAt: NOW - 6 * DAY, costMicros: 1000 * (i + 1) }] })),
    ],
    12,
  );

  it("sums today and the 7 days, and ranks the conversations by the 7 days", () => {
    const s = spendOf(spent, "conversation", NOW);
    expect(s.todayMicros).toBe(2_250_000);
    expect(s.weekMicros).toBe(3_300_000);
    expect(s.top.map((l) => l.key)).toEqual(["c_b", "c_a", "c_c", "c_h", "c_g"]);
    expect(s.top[1]).toEqual({ key: "c_a", label: "A", conversation: "c_a", todayMicros: 250_000, weekMicros: 1_250_000, todayPlanMicros: 0, weekPlanMicros: 0 });
    expect(s.partial).toBe(true);
  });

  it("ranks the agents, each conversation's spend added to its agent's", () => {
    const s = spendOf(spent, "agent", NOW);
    expect(s.top).toEqual([
      { key: "agent:rust.writer", label: "rust.writer", todayMicros: 2_000_000, weekMicros: 2_000_000, todayPlanMicros: 0, weekPlanMicros: 0 },
      { key: "agent:assistant", label: "assistant", todayMicros: 250_000, weekMicros: 1_300_000, todayPlanMicros: 0, weekPlanMicros: 0 },
    ]);
    expect(spendOf(list([row("c_z")]), "agent", NOW)).toEqual({ todayMicros: 0, weekMicros: 0, todayPlanMicros: 0, weekPlanMicros: 0, top: [], partial: false });
  });

  it("counts a plan turn in percent of the window, apart from the dollars: its estimate is never added", () => {
    const mixed = list([
      row("c_p", { title: "P", spend: [{ startedAt: NOW - HOUR, costMicros: 9_000_000, planMicros: 5_000_000 }, { startedAt: NOW - 2 * DAY, costMicros: 8_000_000, planMicros: 2_500_000 }, { startedAt: NOW - HOUR, costMicros: 500_000 }] }),
      row("c_q", { title: "Q", spend: [{ startedAt: NOW - HOUR, costMicros: 100_000 }] }),
      row("c_r", { title: "R", spend: [{ startedAt: NOW - HOUR, costMicros: 1_000_000, planMicros: 0 }] }),
    ]);
    const s = spendOf(mixed, "conversation", NOW);
    expect(s).toMatchObject({ todayMicros: 600_000, weekMicros: 600_000, todayPlanMicros: 5_000_000, weekPlanMicros: 7_500_000 });
    expect(s.top.map((l) => l.key)).toEqual(["c_p", "c_q"]);
    expect(s.top[0]).toMatchObject({ weekMicros: 500_000, weekPlanMicros: 7_500_000, todayPlanMicros: 5_000_000 });
  });

  it("keeps the plan fields of a row and a turn when they are numbers, and leaves them out otherwise", () => {
    const checked = asConversationList({
      conversations: [
        { id: "c_1", state: "working", planMicros: 5_000_000, planCostMicros: 2_000_000, turn: { status: "running", planMicros: 1_000_000 }, spend: [{ startedAt: 1, costMicros: 2, planMicros: 3 }, { startedAt: 2, costMicros: 4, planMicros: "x" }] },
        { id: "c_2", state: "working", planMicros: -1, planCostMicros: "no" },
      ],
    });
    expect(checked?.conversations[0]).toMatchObject({ planMicros: 5_000_000, planCostMicros: 2_000_000, turn: { planMicros: 1_000_000 }, spend: [{ startedAt: 1, costMicros: 2, planMicros: 3 }, { startedAt: 2, costMicros: 4 }] });
    expect(checked?.conversations[0]?.spend?.[1]).not.toHaveProperty("planMicros");
    expect(checked?.conversations[1]).not.toHaveProperty("planMicros");
    expect(checked?.conversations[1]).not.toHaveProperty("planCostMicros");
  });

  it("writes a share of the plan's window from micros", () => {
    const w = words("en");
    expect(w.plan(5_000_000)).toBe("5 %");
    expect(w.plan(2_500_000)).toBe("2.5 %");
    expect(w.plan(12_400_000)).toBe("12 %");
    expect(w.plan(40_000)).toBe("<0.1 %");
    expect(w.plan(0)).toBe("0 %");
    expect(spentText(w, 0, 0)).toBe("$0.00");
    expect(spentText(w, 1_250_000, 0)).toBe("$1.25");
    expect(spentText(w, 0, 5_000_000)).toBe("5 %");
    expect(spentText(w, 1_250_000, 5_000_000)).toBe("$1.25 · 5 %");
  });

  it("words a running turn's cost against its allowance in the turn's own unit", () => {
    const w = words("en");
    const turn = { running: true, steps: 2, stepAllowance: 0, costMicros: 420_000, costAllowanceMicros: 2_000_000 };
    expect(turnWords(w, row("c_t", { turn }))).toBe("Assistant · 2 steps · $0.42 of $2.00");
    expect(turnWords(w, row("c_t", { turn: { ...turn, planMicros: 1_500_000, costAllowanceMicros: 5_000_000 } }))).toBe("Assistant · 2 steps · 1.5 % of 5 %");
    expect(turnWords(w, row("c_t", { turn: { ...turn, planMicros: 1_500_000, costAllowanceMicros: 0 } }))).toBe("Assistant · 2 steps · 1.5 %");
  });

  it("writes dollars from micros, a third digit under a dollar", () => {
    const w = words("en");
    expect(w.usd(1_250_000)).toBe("$1.25");
    expect(w.usd(34_000)).toBe("$0.034");
    expect(w.usd(0)).toBe("$0.00");
    expect(w.usd(12_345_678_900)).toBe("$12,345.68");
  });
});
