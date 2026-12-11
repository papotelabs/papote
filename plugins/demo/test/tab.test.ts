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
  it("draws the history the backend gives", async () => {
    await start();
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "Dice", icon: "dices" });
    expect(shell.one("ui-page-header").props.meta).toContain("An example plugin tab. The Assistant rolls with the demo.roll_dice tool; you roll here.");
    expect(bar().props.items).toEqual([{ key: "roll", label: "Roll 2d6", icon: "dices", tone: "primary" }]);
    expect(shell.all("ui-heading").map((h) => h.props.level)).toEqual([3, 3]);
    expect(shell.one("ui-stat", { label: "Rolls" }).props.value).toBe("3 rolls so far");
    expect(shell.one("ui-stat", { label: "Last total" }).props.value).toBe("9 of 12");
    expect(shell.one("ui-progress").props).toMatchObject({ max: 12, value: 9 });
    expect(shell.all("ui-table-row")).toHaveLength(1);
  });

  it("shows the empty state before the first roll", async () => {
    await start({}, { count: 0, recent: [] });
    expect(shell.one("ui-empty").props.title).toBe("No roll yet");
    expect(shell.one("ui-stat", { label: "Last total" }).props.value).toBe("None yet");
  });

  it("rolls 2d6 and redraws from the rolled event", async () => {
    await start();
    pressRoll();
    await shell.settle();
    expect(shell.calls.find((c) => c.handler === "roll")?.args).toEqual({ count: 2, sides: 6 });
    shell.viewEvent("rolled", { count: 4, recent: [{ count: 1, sides: 20, rolls: [17], total: 17 }] });
    await shell.settle();
    expect(shell.one("ui-stat", { label: "Rolls" }).props.value).toBe("4 rolls so far");
    expect(shell.one("ui-stat", { label: "Last total" }).props.value).toBe("17 of 20");
  });

  it("says why a roll failed", async () => {
    await start({ roll: () => { throw new Error("dice broke"); } });
    pressRoll();
    await shell.settle();
    expect(shell.text()).toContain("The roll failed: dice broke");
    expect(rollItem()?.disabled).toBeFalsy();
  });

  it("reads the history again when the event carries another shape", async () => {
    await start();
    const before = shell.calls.filter((c) => c.handler === "history").length;
    shell.viewEvent("rolled", { odd: true });
    await shell.settle();
    expect(shell.calls.filter((c) => c.handler === "history")).toHaveLength(before + 1);
  });

  it("checks the history the backend answers, and says so when it has another shape", async () => {
    await start({ history: () => ({ count: "three", recent: null }) });
    expect(shell.text()).toContain("Could not read the rolls: the backend answered something else");
    expect(shell.all("ui-table-row")).toHaveLength(0);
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

  it("says when the backend answers a probe with something else", async () => {
    await start({ probe: () => ({ nope: 1 }) });
    shell.event(labelled("Read the workspace"), "press");
    await shell.settle();
    expect(shell.text()).toContain("The probe failed: the backend answered something else");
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
