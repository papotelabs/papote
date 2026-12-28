// The Dice tab (views/tab.ts) against a stand-in shell and backend: what it draws from the history,
// what it calls, how it words a probe's outcome, and that a page built again during a call does not
// kill the view.

import { describe, expect, it, vi } from "vitest";
import type { History, Probe } from "../shared/types.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";

const SLOT = "shell.tab";
const CONTEXT = { path: "", query: {} };
const wait = (ms = 20) => new Promise((done) => setTimeout(done, ms));
const twoDice: History = { count: 3, recent: [{ count: 2, sides: 6, rolls: [4, 5], total: 9 }] };

let shell: FakeShell;

async function start(handlers: Record<string, Handler> = {}, history: History = twoDice): Promise<void> {
  shell = new FakeShell({ history: () => history, roll: () => ({ count: 2, sides: 6, rolls: [1, 2], total: 3 }), ...handlers });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(SLOT, CONTEXT);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The shell resends `init` in another language: the tab builds its page again. */
async function changeLocale(locale: string): Promise<void> {
  shell.post({ t: "init", api: 1, slot: SLOT, context: CONTEXT, theme: { mode: "light", tokens: {} }, locale, size: "regular" });
  await wait();
}

/** The header's toolbar, and Roll pressed in it. */
const bar = (): Node => shell.one("ui-page-toolbar");
const pressRoll = (): void => shell.event(bar(), "press", { key: "roll" });
const rollItem = () => (bar().props.items as { key: string; disabled?: boolean }[]).find((i) => i.key === "roll");

const labelled = (label: string): Node => {
  const found = shell.all("ui-button").filter((b) => shell.textOf(b) === label);
  if (found.length !== 1) throw new Error(`${found.length} buttons "${label}"`);
  return found[0] as Node;
};

/** A handler that answers when `release` is called. */
function held<T>(value: T): { handler: Handler; release: () => void } {
  let release: () => void = () => undefined;
  const gate = new Promise<void>((done) => {
    release = done;
  });
  return { handler: async () => (await gate, value), release };
}

describe("the Dice tab", () => {
  it("draws the history the backend gives: two cards, the last rolls, the sandbox, the widget last", async () => {
    await start();
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "Dice", icon: "dices" });
    expect(shell.one("ui-page-header").props.meta).toContain("An example plugin tab. The Assistant rolls with the demo.roll_dice tool; you roll here.");
    expect(bar().props.items).toEqual([{ key: "roll", label: "Roll 2d6", icon: "dices", tone: "primary" }]);
    // In the page's order (`all` lists the nodes in the order they were made).
    expect([...shell.walk()].filter((n) => n.tag === "ui-heading").map((h) => [h.props.level, shell.textOf(h)])).toEqual([[3, "Last rolls"], [3, "Sandbox"], [3, "A widget in a slot"]]);
    expect(shell.one("ui-grid").props.columns).toBe(2);
    expect(shell.all("ui-grid-cell").map((c) => c.props.columns)).toEqual([1, 1]);
    expect(shell.one("ui-stat", { label: "Rolls" }).props).toMatchObject({ value: "3", hint: "In this workspace" });
    expect(shell.one("ui-stat", { label: "Last roll" }).props).toMatchObject({ value: "9 of 12", hint: "4 + 5" });
    expect(shell.all("ui-progress")).toEqual([]);
    expect(shell.all("ui-table-row")).toHaveLength(1);
    const body = [...shell.walk()].find((n) => n.tag === "ui-stack" && n.props.pad === 3)!;
    expect(shell.nodes.get(body.children.at(-1)!)?.tag).toBe("ui-slot");
  });

  it("says it reads the rolls while nothing was read yet", async () => {
    const history = held(twoDice);
    shell = new FakeShell({ history: history.handler });
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init(SLOT, CONTEXT);
    await vi.waitFor(() => expect(shell.one("ui-empty").props.title).toBe("Reading the rolls…"));
    expect(shell.one("ui-spinner").props.label).toBe("Reading the rolls…");
    history.release();
    await shell.settle();
    expect(shell.all("ui-spinner")).toEqual([]);
  });

  it("shows only the empty state before the first roll", async () => {
    await start({}, { count: 0, recent: [] });
    expect(shell.one("ui-empty").props.title).toBe("No roll yet");
    expect(shell.all("ui-stat")).toEqual([]);
  });

  it("rolls 2d6 and redraws from the rolled event", async () => {
    await start();
    pressRoll();
    await shell.settle();
    expect(shell.calls.find((c) => c.handler === "roll")?.args).toEqual({ count: 2, sides: 6 });
    shell.viewEvent("rolled", { count: 4, recent: [{ count: 1, sides: 20, rolls: [17], total: 17 }] });
    await shell.settle();
    expect(shell.one("ui-stat", { label: "Rolls" }).props.value).toBe("4");
    expect(shell.one("ui-stat", { label: "Last roll" }).props.value).toBe("17 of 20");
  });

  it("tells a failed roll in a toast", async () => {
    await start({ roll: () => { throw new Error("dice broke"); } });
    pressRoll();
    await shell.settle();
    expect(shell.told("danger")).toEqual(["The roll failed: dice broke"]);
    expect(shell.text()).not.toContain("dice broke");
    expect(shell.reds()).toEqual([]);
    expect(rollItem()?.disabled).toBeFalsy();
  });

  it("reads the history again when the event carries another shape", async () => {
    await start();
    const before = shell.calls.filter((c) => c.handler === "history").length;
    shell.viewEvent("rolled", { odd: true });
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "history")).toHaveLength(before + 1);
  });

  it("checks the history the backend answers: a toast, the rolls not loaded, and Retry", async () => {
    let answer: unknown = { count: "three", recent: null };
    await start({ history: () => answer });
    expect(shell.told("danger")).toEqual(["Could not read the rolls: the backend answered something else"]);
    expect(shell.text()).toContain("Rolls not loaded");
    expect(shell.all("ui-table-row")).toHaveLength(0);
    expect(shell.reds()).toEqual([]);
    answer = twoDice;
    shell.event(labelled("Retry"), "press");
    await shell.settle();
    expect(shell.text()).not.toContain("Rolls not loaded");
    expect(shell.all("ui-table-row")).toHaveLength(1);
  });

  it("keeps the Retry button when a read fails again", async () => {
    await start({ history: () => { throw new Error("backend gone"); } });
    const retry = labelled("Retry").id;
    shell.event(labelled("Retry"), "press");
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "history")).toHaveLength(2);
    expect(shell.text()).toContain("Rolls not loaded");
    expect(labelled("Retry").id).toBe(retry);
  });

  it("gives its widget only the context the slot declares", async () => {
    await start();
    expect(shell.one("ui-slot").props.context).toEqual({ label: expect.any(String) });
  });

  it("words a probe's outcome itself, from what was tried and the path", async () => {
    const answer: Probe = { what: "write-workspace", path: "/workspace/f.txt", allowed: false, message: "BACKEND ENGLISH" };
    await start({ probe: () => answer });
    shell.event(labelled("Write in the workspace"), "press");
    await shell.settle();
    expect(shell.text()).toContain("Refused, as expected: writing /workspace/f.txt.");
    expect(shell.text()).not.toContain("BACKEND ENGLISH");
    expect(shell.one("ui-text", { tone: "warning" })).toBeDefined();
    expect(labelled("Write in the workspace").props.disabled).toBeFalsy();
  });

  it("tells in a toast when the backend answers a probe with something else", async () => {
    await start({ probe: () => ({ nope: 1 }) });
    shell.event(labelled("Read the workspace"), "press");
    await shell.settle();
    expect(shell.told("danger")).toEqual(["The probe failed: the backend answered something else"]);
    expect(shell.reds()).toEqual([]);
  });

  it("survives the page being built again during a roll", async () => {
    const roll = held({ count: 2, sides: 6, rolls: [1, 2], total: 3 });
    await start({ roll: roll.handler });
    pressRoll();
    await wait();
    expect(rollItem()?.disabled).toBe(true);
    await changeLocale("fr");
    roll.release();
    await shell.settle();
    expect(shell.refused).toEqual([]);
    expect(rollItem()?.disabled).toBeFalsy();
  });

  it("survives the page being built again during a probe, and leaves the new buttons usable", async () => {
    const probe = held<Probe>({ what: "read-workspace", path: "/workspace", allowed: true, message: "" });
    await start({ probe: probe.handler });
    shell.event(labelled("Read the workspace"), "press");
    await wait();
    await changeLocale("fr");
    probe.release();
    await shell.settle();
    expect(shell.refused).toEqual([]);
    for (const b of shell.all("ui-button").filter((n) => n.props.icon !== "dices")) expect(b.props.disabled).toBeFalsy();
  });
});
