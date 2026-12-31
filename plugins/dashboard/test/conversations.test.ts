// The conversation panels in the Dashboard tab, against a stand-in shell and backend whose
// `conversations.list` filters as the core does: what each draws, the links that open a
// conversation, their settings saved in the panel's config, and when they read again.

import { describe, expect, it, vi } from "vitest";
import type { DashboardData, PanelData } from "../shared/types.ts";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadDashboard.ts";

let shell: FakeShell;
let backend: FakeBackend;
/** The workspace's conversations, as the core lists them. */
let conversations: Record<string, unknown>[] = [];
/** The next answers: `denied` as without the grant, `garbage` not a list. */
let mode: "ok" | "denied" | "garbage" = "ok";
/** Matches past the answer's limit, and the cost cap per turn (0: none). */
let beyond = 0;
let cap = 2.5;

const NOW = Date.now();
const HOUR = 3_600_000;

function listFor(a: Record<string, unknown>): unknown {
  if (mode === "denied") throw new Error('conversation.list: plugin dashboard is not granted the workspace\'s conversations (permissions.host: ["conversations.read"])');
  if (mode === "garbage") return "nope";
  const states = a.states as string[] | undefined;
  // The core keeps the interrupted ones with `needs-you` (conversation_list.rs).
  const wanted = (state: string) => states === undefined || states.includes(state) || (state === "interrupted" && states.includes("needs-you"));
  const kept = conversations.filter((c) => wanted(c.state as string) && (a.tag === undefined || (c.tags as string[]).includes(a.tag as string)));
  return { conversations: kept, total: kept.length + beyond, caps: { maxStepsPerTurn: 40, maxCostPerTurn: cap } };
}

function conv(id: string, state: string, more: Record<string, unknown> = {}): Record<string, unknown> {
  return { id, title: `Title ${id}`, state, tags: [], agent: "assistant", createdAt: NOW - 9 * HOUR, lastActiveAt: NOW, costMicros: 0, ...more };
}

function panel(id: string, kind: string, column: number, row: number, config: Record<string, unknown> = {}): PanelData {
  return { id, plugin: "dashboard", panel: kind, title: kind, width: 2, height: "fit", column, row, config };
}

async function start(panels: PanelData[], list: Record<string, unknown>[] = []): Promise<void> {
  conversations = list;
  mode = "ok";
  beyond = 0;
  cap = 2.5;
  backend = new FakeBackend([{ id: "d_1", name: "Today", icon: "kanban", panels }] satisfies DashboardData[]);
  shell = new FakeShell({ ...backend.handlers(), "conversations.list": listFor });
  shell.install();
  vi.resetModules();
  await import("../views/dashboard.ts");
  shell.init(["d_1"]);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const reads = () => shell.calls.filter((c) => c.handler === "conversations.list");
const keys = () => shell.all("ui-list-item").map((n) => n.props.key);

async function act(node: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(node, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function heard(message: Record<string, unknown>): Promise<void> {
  shell.post(message);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

describe("Needs you", () => {
  it("lists who waits, last active first, why, and a link that opens each", async () => {
    await start(
      [panel("p_n", "needs-you", 1, 1)],
      [
        conv("c_1", "needs-you", { waitingOn: "question", lastActiveAt: NOW - HOUR }),
        conv("c_2", "your-turn", { title: "" }),
        conv("c_3", "working"),
        conv("c_4", "needs-you", { waitingOn: "approval", lastActiveAt: NOW - 2 * HOUR }),
      ],
    );
    expect(reads().map((c) => c.args)).toEqual([{ states: ["needs-you", "your-turn"], limit: 50 }]);
    expect(keys()).toEqual(["c_2", "c_1", "c_4"]);
    expect(shell.all("ui-link").map((n) => n.props.href)).toEqual(["papote:?c=c_2", "papote:?c=c_1", "papote:?c=c_4"]);
    expect(shell.textOf(shell.one("ui-list-item", { key: "c_2" }))).toBe("Untitled conversation Your turn");
    expect(shell.textOf(shell.one("ui-list-item", { key: "c_1" }))).toBe("Title c_1 Asks you a question");
    expect(shell.one("ui-item-list").props.label).toBe("Conversations that need you");
    // Not lent: no band, no plugin badge.
    expect(shell.one("ui-panel").props.lent).toBeUndefined();
  });

  it("lists a conversation a restart interrupted, here and by tag, and counts none as hidden", async () => {
    await start(
      [panel("p_n", "needs-you", 1, 1), panel("p_t", "by-tag", 1, 2, { tag: "x" })],
      [conv("c_1", "interrupted", { tags: ["x"] })],
    );
    expect(shell.all("ui-list-item").map((n) => shell.textOf(n))).toEqual(["Title c_1 Interrupted", "Title c_1 Interrupted"]);
    expect(shell.all("ui-badge", { tone: "warning" })).toHaveLength(2);
    expect(shell.text()).not.toContain("more");
  });

  it("says when nothing waits, and counts what it does not show", async () => {
    await start([panel("p_n", "needs-you", 1, 1)], [conv("c_3", "working")]);
    expect(shell.one("ui-empty").props.title).toBe("Nothing waits on you");
    conversations = Array.from({ length: 10 }, (_, i) => conv(`c_${i}`, "needs-you", { lastActiveAt: NOW - i * HOUR }));
    beyond = 2;
    shell.viewEvent("conversations.changed");
    await shell.settle();
    expect(keys()).toHaveLength(8);
    expect(shell.text()).toContain("4 more");
  });
});

describe("Working now", () => {
  it("shows each running turn's agent, steps and cost against its allowance", async () => {
    await start(
      [panel("p_w", "working", 1, 1)],
      [
        conv("c_1", "working", { agent: "rust.writer", turn: { status: "running", startedAt: NOW, steps: 12, stepAllowance: 40, costMicros: 420_000, costAllowanceMicros: 2_000_000 } }),
        conv("c_2", "working", { turn: { status: "running", startedAt: NOW, steps: 3, stepAllowance: 0, costMicros: 5000, costAllowanceMicros: 0 } }),
      ],
    );
    // One quiet line under the link: the agent as the shell names it, the caps only when there are any.
    expect(shell.textOf(shell.one("ui-list-item", { key: "c_1" }))).toBe("Title c_1 rust.writer · 12 of 40 steps · $0.42 of $2.00");
    expect(shell.textOf(shell.one("ui-list-item", { key: "c_2" }))).toBe("Title c_2 Assistant · 3 steps · $0.005");
  });

  it("shows a turn on a plan as a percent of the 5-hour window, against an allowance in percent", async () => {
    await start(
      [panel("p_w", "working", 1, 1)],
      [conv("c_1", "working", { turn: { status: "running", startedAt: NOW, steps: 2, stepAllowance: 0, costMicros: 900_000, costAllowanceMicros: 5_000_000, planMicros: 1_500_000 } })],
    );
    expect(shell.textOf(shell.one("ui-list-item", { key: "c_1" }))).toBe("Title c_1 Assistant · 2 steps · 1.5 % of 5 %");
  });

  it("says when nothing is working", async () => {
    await start([panel("p_w", "working", 1, 1)]);
    expect(shell.one("ui-empty").props.title).toBe("Nothing is working");
  });
});

describe("reading again", () => {
  it("shares one read between panels asking the same, reads on conversations.changed, and once shown after a change heard hidden", async () => {
    await start([panel("p_a", "needs-you", 1, 1), panel("p_b", "needs-you", 3, 1)], [conv("c_1", "needs-you")]);
    expect(reads()).toHaveLength(1);
    expect(keys()).toEqual(["c_1", "c_1"]);

    conversations.push(conv("c_2", "your-turn", { lastActiveAt: NOW + 1 }));
    shell.viewEvent("conversations.changed");
    await shell.settle();
    expect(reads()).toHaveLength(2);
    expect(keys()).toEqual(["c_2", "c_1", "c_2", "c_1"]);

    // An answer that shows nothing new draws nothing.
    const drawn = shell.records.length;
    shell.viewEvent("conversations.changed");
    await shell.settle();
    expect(reads()).toHaveLength(3);
    expect(shell.records.length).toBe(drawn);

    await heard({ t: "hidden" });
    shell.viewEvent("conversations.changed");
    shell.viewEvent("conversations.changed");
    await shell.settle();
    expect(reads()).toHaveLength(3);
    await heard({ t: "visible" });
    expect(reads()).toHaveLength(4);

    // The tab shown again (its address sent again) reads too; no timer reads on its own.
    shell.context(["d_1"]);
    await shell.settle();
    expect(reads()).toHaveLength(5);
  });

  it("says the missing grant as the panel's state, with the way to it; a read that failed in a toast, with Retry in its place", async () => {
    await start([panel("p_n", "needs-you", 1, 1)], [conv("c_1", "needs-you")]);
    mode = "denied";
    shell.viewEvent("conversations.changed");
    await shell.settle();
    expect(shell.one("ui-empty").props).toMatchObject({ title: "No access", icon: "lock", text: expect.stringContaining("grant it “Sees this workspace's conversations”") });
    expect(shell.one("ui-link").props.href).toBe("papote:settings/plugins/dashboard");
    expect(shell.toasts()).toEqual([]);

    mode = "garbage";
    shell.viewEvent("conversations.changed");
    await shell.settle();
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "dashboard-conversations", tone: "danger", text: "Could not read the conversations: the answer was not a list of conversations", action: { label: "Retry" } })]);
    expect(shell.text()).toContain("Conversations not loaded");
    expect(shell.reds()).toEqual([]);

    mode = "ok";
    await act(shell.byText("ui-button", "Retry"));
    expect(keys()).toEqual(["c_1"]);
  });
});

describe("Spend", () => {
  const spent = [
    conv("c_1", "done", { agent: "assistant", spend: [{ startedAt: NOW, costMicros: 1_500_000 }] }),
    conv("c_2", "your-turn", { agent: "rust.writer", spend: [{ startedAt: NOW - 3 * 24 * HOUR, costMicros: 3_000_000 }] }),
    conv("c_3", "ended", { agent: "assistant", spend: [{ startedAt: NOW, costMicros: 20_000 }] }),
  ];

  it("totals today and the last 7 days, ranks by conversation, and shows the cap per turn", async () => {
    await start([panel("p_s", "spend", 1, 1)], spent);
    const since = reads()[0]?.args.since as number;
    expect(reads()[0]?.args.limit).toBe(200);
    expect(NOW - since).toBeGreaterThanOrEqual(6 * 24 * HOUR);
    expect(NOW - since).toBeLessThan(7 * 24 * HOUR);
    expect(shell.all("ui-stat").map((n) => [n.props.label, n.props.value])).toEqual([
      ["Today", "$1.52"],
      ["Last 7 days", "$4.52"],
    ]);
    expect(keys()).toEqual(["c_2", "c_1", "c_3"]);
    expect(shell.textOf(shell.one("ui-list-item", { key: "c_2" }))).toBe("Title c_2 $3.00 · today $0.00");
    expect(shell.text()).toContain("Cap per turn: $2.50 on a pay-per-token provider, or 2.5 % of the plan's 5-hour window.");
    expect(shell.one("ui-segmented").props).toMatchObject({ label: "Top 5 by", value: "conversation" });
  });

  it("shows a plan turn's share of the 5-hour window beside the dollars, never added to them", async () => {
    await start([panel("p_s", "spend", 1, 1)], [
      conv("c_1", "done", { spend: [{ startedAt: NOW, costMicros: 7_000_000, planMicros: 4_000_000 }, { startedAt: NOW, costMicros: 1_500_000 }] }),
      conv("c_2", "done", { spend: [{ startedAt: NOW, costMicros: 2_000_000, planMicros: 3_000_000 }] }),
    ]);
    expect(shell.all("ui-stat").map((n) => [n.props.label, n.props.value])).toEqual([
      ["Today", "$1.50 · 7 %"],
      ["Last 7 days", "$1.50 · 7 %"],
    ]);
    expect(shell.textOf(shell.one("ui-list-item", { key: "c_1" }))).toBe("Title c_1 $1.50 · 4 % · today $1.50 · 4 %");
    expect(shell.textOf(shell.one("ui-list-item", { key: "c_2" }))).toBe("Title c_2 3 % · today 3 %");
  });

  it("ranks by agent once toggled, saved in the panel's settings", async () => {
    await start([panel("p_s", "spend", 1, 1)], spent);
    await act(shell.one("ui-segmented"), "change", { value: "agent" });
    const saved = shell.calls.find((c) => c.handler === "dashboard.save")?.args.dashboard as DashboardData;
    expect(saved.panels[0]?.config).toEqual({ by: "agent" });
    expect(keys()).toEqual(["agent:rust.writer", "agent:assistant"]);
    expect(shell.textOf(shell.one("ui-list-item", { key: "agent:assistant" }))).toBe("Assistant $1.52 · today $1.52");
    expect(shell.one("ui-item-list").props.label).toBe("Spent most over the last 7 days, by agent");

    // A choice not saved puts the toggle back and says why, in a toast.
    backend.failNext = "disk full";
    await act(shell.one("ui-segmented"), "change", { value: "conversation" });
    expect(shell.one("ui-segmented").props.value).toBe("agent");
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "dashboard-save", tone: "danger", text: "Could not save the choice: disk full" })]);
    expect(shell.text()).not.toContain("disk full");
  });

  it("says when nothing was spent, when there is no cap, and when it counts only the latest", async () => {
    await start([panel("p_s", "spend", 1, 1)], [conv("c_1", "done", { spend: [] })]);
    expect(shell.text()).toContain("Nothing spent in the last 7 days.");
    beyond = 30;
    cap = 0;
    shell.viewEvent("conversations.changed");
    await shell.settle();
    expect(shell.text()).toContain("No cap per turn on cost.");
    expect(shell.text()).toContain("Counts the 1 most recently active conversations.");
  });

  it("one row tall, says the two totals as text alone, and is drawn again when its height changes", async () => {
    await start([{ ...panel("p_s", "spend", 1, 1), width: 1, height: 1 }], spent);
    const sized = async (height: number) => {
      const d = backend.dashboards[0] as DashboardData;
      backend.dashboards = [{ ...d, panels: d.panels.map((p) => ({ ...p, height })) }];
      backend.version += 1;
      shell.viewEvent("changed", { version: backend.v });
      await shell.settle();
      expect(shell.refused).toEqual([]);
    };
    const whole = () => [shell.all("ui-segmented").length, shell.all("ui-stat").length, shell.all("ui-item-list").length];
    expect(whole()).toEqual([0, 0, 0]);
    expect(shell.text()).toContain("Today $1.52 Last 7 days $4.52");
    await sized(2);
    expect(whole()).toEqual([1, 2, 1]);
    await sized(1);
    expect(whole()).toEqual([0, 0, 0]);
    expect(shell.text()).toContain("Today $1.52 Last 7 days $4.52");
  });

  it("one row tall, qualifies the two totals in their labels when it counts only the latest", async () => {
    await start([{ ...panel("p_s", "spend", 1, 1), width: 1, height: 1 }], spent);
    expect(shell.text()).not.toContain("(partial)");
    beyond = 30;
    shell.viewEvent("conversations.changed");
    await shell.settle();
    expect(shell.text()).toContain("Today (partial) $1.52 Last 7 days (partial) $4.52");
    expect(shell.all("ui-stat")).toHaveLength(0);
  });
});

describe("By tag", () => {
  const tagged = [
    conv("c_1", "needs-you", { tags: ["pr-ready"] }),
    conv("c_2", "working", { tags: ["pr-ready", "x"], lastActiveAt: NOW - HOUR }),
    conv("c_3", "done", { tags: ["pr-ready"] }),
    conv("c_4", "working", { tags: ["x"] }),
  ];

  it("asks for a tag, saves it, then lists the open conversations carrying it", async () => {
    await start([panel("p_t", "by-tag", 1, 1)], tagged);
    expect(reads()).toHaveLength(0);
    expect(shell.one("ui-empty").props.title).toBe("Which tag?");
    const field = shell.one("ui-text-field", { label: "Tag", placeholder: "Example: pr-ready" });
    expect(shell.one("ui-empty").children).toEqual([field.id, shell.byText("ui-button", "Show").id]);
    shell.post({ t: "event", node: field.id, name: "input", payload: { value: " PR Ready " }, seq: 1 });
    await act(shell.byText("ui-button", "Show"));
    const saved = shell.calls.find((c) => c.handler === "dashboard.save")?.args.dashboard as DashboardData;
    expect(saved.panels[0]?.config).toEqual({ tag: "pr-ready" });
    expect(reads().map((c) => c.args)).toEqual([{ tag: "pr-ready", states: ["needs-you", "your-turn", "working"], limit: 50 }]);
    expect(keys()).toEqual(["c_1", "c_2"]);
    expect(shell.textOf(shell.one("ui-list-item", { key: "c_2" }))).toBe("Title c_2 Working");
    expect(shell.all("ui-text-field")).toHaveLength(0);
    expect(shell.textOf(shell.one("ui-badge", { icon: "tag" }))).toBe("pr-ready");
  });

  it("changes the tag, or keeps it on Cancel; says when no open conversation carries it", async () => {
    await start([panel("p_t", "by-tag", 1, 1, { tag: "x" })], tagged);
    expect(keys()).toEqual(["c_4", "c_2"]);
    await act(shell.one("ui-button", { label: "Change tag of by-tag" }));
    expect(shell.one("ui-text-field").props.value).toBe("x");
    await act(shell.byText("ui-button", "Cancel"));
    expect(shell.all("ui-text-field")).toHaveLength(0);

    await act(shell.one("ui-button", { label: "Change tag of by-tag" }));
    const field = shell.one("ui-text-field");
    await act(field, "submit", { value: "nothing-here" });
    expect(shell.one("ui-empty").props.title).toBe("No open conversation is tagged nothing-here");
    expect(reads().at(-1)?.args.tag).toBe("nothing-here");

    // A tag not saved stays in its field; why is a toast.
    await act(shell.one("ui-button", { label: "Change tag of by-tag" }));
    backend.failNext = "disk full";
    await act(shell.one("ui-text-field"), "submit", { value: "y" });
    expect(shell.told("danger")).toEqual(["Could not save the tag: disk full"]);
    expect(shell.reds()).toEqual([]);
    expect(shell.all("ui-text-field")).toHaveLength(1);
  });
});

describe("Enter on a row, or a double-click of it (the list's activate)", () => {
  /** The workspace links the view followed, in order. */
  const followed = () => shell.sent("navigate").map((m) => m.route);
  const list = (label: string) => shell.one("ui-item-list", { label });
  const turn = { status: "running", startedAt: NOW, steps: 1, stepAllowance: 40, costMicros: 0, costAllowanceMicros: 0 };

  it("opens the row's conversation in Needs you, Working now and By tag, as the row's link does", async () => {
    await start(
      [panel("p_n", "needs-you", 1, 1), panel("p_w", "working", 3, 1), panel("p_t", "by-tag", 1, 2, { tag: "x" })],
      [conv("c_1", "needs-you", { waitingOn: "question" }), conv("c_2", "working", { turn }), conv("c_3", "your-turn", { tags: ["x"], lastActiveAt: NOW - HOUR })],
    );
    expect(followed()).toEqual([]);
    await act(list("Conversations that need you"), "activate", { key: "c_3" });
    await act(list("Conversations working now"), "activate", { key: "c_2" });
    await act(list("Open conversations tagged x"), "activate", { key: "c_3" });
    expect(followed()).toEqual(["papote:?c=c_3", "papote:?c=c_2", "papote:?c=c_3"]);
    // Each is the address of the link in its row.
    expect(shell.all("ui-link").map((n) => n.props.href)).toEqual(expect.arrayContaining(["papote:?c=c_2", "papote:?c=c_3"]));

    // A key the list does not hold opens nothing: c_2 is not waiting, c_9 is no conversation.
    await act(list("Conversations that need you"), "activate", { key: "c_2" });
    await act(list("Conversations working now"), "activate", { key: "c_9" });
    await act(list("Open conversations tagged x"), "activate", { key: 7 });
    expect(followed()).toHaveLength(3);
  });

  it("opens a conversation's row in Spend, and nothing for an agent's", async () => {
    const spent = [conv("c_1", "done", { agent: "rust.writer", spend: [{ startedAt: NOW, costMicros: 1_500_000 }] })];
    await start([panel("p_s", "spend", 1, 1)], spent);
    await act(list("Spent most over the last 7 days, by conversation"), "activate", { key: "c_1" });
    expect(followed()).toEqual(["papote:?c=c_1"]);

    await act(shell.one("ui-segmented"), "change", { value: "agent" });
    expect(keys()).toEqual(["agent:rust.writer"]);
    await act(list("Spent most over the last 7 days, by agent"), "activate", { key: "agent:rust.writer" });
    await act(list("Spent most over the last 7 days, by agent"), "activate", { key: "c_1" });
    expect(followed()).toEqual(["papote:?c=c_1"]);
  });
});
