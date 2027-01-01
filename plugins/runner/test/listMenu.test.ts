// The Runner tab's list (views/tab.ts, scriptList.ts, menu.ts, summary.ts) against a stand-in
// shell and backend: selecting several scripts, what the right side shows then, the right-click
// menu of a script and of a selection, and the keys the list hands to the tab.

import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { FakeBackend, type FakeScript } from "./backend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";

let shell: FakeShell;
let backend: FakeBackend;

const dev: FakeScript = { name: "dev", command: "pnpm dev", cwd: "web" };
const test: FakeScript = { name: "test", command: "cargo test" };
const docs: FakeScript = { name: "docs", command: "mkdocs serve" };

async function start(b = new FakeBackend([dev, test, docs]), query: Record<string, string> = {}, size = "wide"): Promise<void> {
  backend = b;
  shell = new FakeShell(backend.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(query, size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function send(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

function calls(handler: string): Record<string, unknown>[] {
  return shell.calls.filter((c) => c.handler === handler).map((c) => c.args);
}

const list = (): Node => shell.one("ui-list");
/** The title of the right side's header: the last one drawn, the list's own coming first. */
const heading = (): string => String((shell.all("ui-page-header").at(-1) as Node).props.title);

type Item = { key: string; label: string; disabled?: boolean };
/** Every header action, in every `ui-page-toolbar`. */
const actions = (): Item[] => shell.all("ui-page-toolbar").flatMap((b) => (b.props.items ?? []) as Item[]);

/** The one header action labelled `label`, and a press of it. */
function action(label: string): Item {
  const found = actions().filter((i) => i.label === label);
  if (found.length !== 1) throw new Error(`${found.length} header actions "${label}"`);
  return found[0] as Item;
}
async function act(label: string): Promise<void> {
  const key = action(label).key;
  const bar = shell.find("ui-page-toolbar", (b) => ((b.props.items ?? []) as Item[]).some((i) => i.label === label));
  await send(bar, "press", { key });
}
const KEYS = ["s:dev", "s:test", "s:docs"];
/** The failures told in toasts, in order; none is ever drawn in the layout. */
function failures(): Record<string, unknown>[] {
  expect(shell.all("ui-callout", { tone: "danger" })).toEqual([]);
  return shell.sent("toast").filter((m) => m.tone === "danger");
}

/** The person selects `selected`, by a click on `key` unless `via` says otherwise. */
async function select(key: string, selected: string[], more: { via?: string; ctrl?: boolean; shift?: boolean; anchor?: number } = {}): Promise<void> {
  const mods = { ctrl: more.ctrl ?? false, shift: more.shift ?? false, alt: false };
  const anchor = more.anchor === undefined ? {} : { anchor: more.anchor };
  await send(list(), "select", { key, index: KEYS.indexOf(key), via: more.via ?? "click", mods, selected, ...anchor });
}

/** A right-click on the row `key`: the shell selects a row outside the selection first, then asks for the menu. */
async function rightClick(key: string, selection: string[] = []): Promise<void> {
  if (!selection.includes(key)) await select(key, [key], { via: "menu" });
  await send(list(), "contextmenu", { key, index: KEYS.indexOf(key), x: 40, y: 60, via: "mouse" });
}

function item(label: string): Node {
  return shell.one("ui-menu-item", { label });
}

/** The menu's entries, each with whether it can be chosen. */
function entries(): string[] {
  return shell.all("ui-menu-item").map((n) => `${String(n.props.label)}${n.props.disabled === true ? " (off)" : ""}`);
}

// The first import of the tab compiles its whole module graph, seconds on a loaded Windows runner,
// and counted in the first test's 5 s it timed out there. It is done once here, with a budget of its
// own, so each test times only its own work: `vi.resetModules` drops the modules, not their
// compiled code.
beforeAll(async () => {
  await start();
  shell.post({ t: "dispose" });
  await shell.settle();
}, 60_000);

// Settled, so what the view writes as it is disposed lands in its own shell, not the next test's.
afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
});

describe("selecting several scripts", () => {
  it("lets the list select several rows and hands it Ctrl+A and Delete", async () => {
    await start();
    expect(list().props.multiselect).toBe(true);
    expect(list().props.keys).toEqual(["Mod+A", "Delete"]);
  });

  it("says how many are selected in place of one script, and starts and stops them all", async () => {
    await start();
    const moves = shell.sent("navigate").length;
    await select("s:test", ["s:dev", "s:test"], { ctrl: true });
    expect(heading()).toBe("2 scripts selected");
    expect(actions().map((i) => i.label)).not.toContain("Edit dev");
    // The address keeps naming one script: a selection is not a place.
    expect(shell.sent("navigate")).toHaveLength(moves);
    await act("Start 2 scripts");
    expect(calls("start")).toEqual([{ name: "dev" }, { name: "test" }]);
    expect(action("Start").disabled).toBe(true);
    await act("Stop 2 scripts");
    expect(calls("stop")).toEqual([{ run: "x_1" }, { run: "x_2" }]);
  });

  it("takes the rows of a Shift range the shell did not hold, and shows them selected", async () => {
    await start();
    await select("s:docs", ["s:dev", "s:docs"], { shift: true, anchor: 0 });
    expect(heading()).toBe("3 scripts selected");
    expect([...(list().props.selected as string[])].sort()).toEqual([...KEYS].sort());
  });

  it("shows the one script a Ctrl+click leaves selected", async () => {
    await start();
    await select("s:test", ["s:dev", "s:test"], { ctrl: true });
    await select("s:dev", ["s:test"], { ctrl: true });
    expect(heading()).toBe("test");
    expect(shell.sent("navigate").at(-1)).toMatchObject({ query: { script: "test" } });
  });

  it("names each script an action failed for, and goes on with the others", async () => {
    await start();
    await select("s:test", ["s:dev", "s:test"], { ctrl: true });
    // Changed since the list was read: the backend refuses it.
    backend.scripts[1] = { ...test, command: "cargo test --all" };
    await act("Start 2 scripts");
    expect(calls("start")).toEqual([{ name: "dev" }, { name: "test" }]);
    // Allow mends it, not trying again: no Retry.
    expect(failures()).toEqual([expect.objectContaining({ id: "runner-tab-act-start", text: "test did not start: it needs your OK first: choose Allow." })]);
    expect(failures()[0]?.action).toBeUndefined();
    expect(heading()).toBe("2 scripts selected");
  });

  it("selects every script on Ctrl+A", async () => {
    await start();
    await send(list(), "key", { name: "Mod+A", mods: { ctrl: true, shift: false, alt: false, meta: false }, key: "s:dev", index: 0 });
    expect(list().props.selected).toEqual(KEYS);
    expect(heading()).toBe("3 scripts selected");
  });

  it("keeps the list at the compact size, and says there why an action failed", async () => {
    await start(new FakeBackend([dev, test, docs]), {}, "compact");
    await select("s:test", ["s:dev", "s:test"], { ctrl: true });
    expect(shell.all("ui-list")).toHaveLength(1);
    backend.scripts[0] = { ...dev, command: "pnpm dev --host" };
    backend.scripts[1] = { ...test, command: "cargo test --all" };
    await rightClick("s:test", ["s:dev", "s:test"]);
    await send(item("Start 2 scripts"), "select");
    // One toast for the one act: how many failed and the first, the whole list as its cause.
    const lines = ["dev did not start: it needs your OK first: choose Allow.", "test did not start: it needs your OK first: choose Allow."];
    expect(failures()).toEqual([expect.objectContaining({ id: "runner-tab-act-start", text: `2 scripts failed. ${lines[0]}`, cause: lines.join("\n") })]);
    expect(shell.all("ui-callout")).toEqual([]);
    expect(shell.all("ui-list")).toHaveLength(1);
  });
});

describe("the menu of a script", () => {
  it("opens where the right-click was, with what applies to a script never run", async () => {
    await start();
    const moves = shell.sent("navigate").length;
    await rightClick("s:test");
    const menu = shell.one("ui-menu");
    expect(menu.props).toMatchObject({ open: true, at: { x: 40, y: 60 }, label: "Actions of test" });
    expect(entries()).toEqual(["Open", "Start", "Restart (off)", "Stop (off)", "Edit", "Delete…"]);
    // The menu is apart from what the right side shows.
    expect(heading()).toBe("dev");
    expect(shell.sent("navigate")).toHaveLength(moves);
  });

  it("starts the script and closes", async () => {
    await start();
    await rightClick("s:test");
    await send(item("Start"), "select");
    expect(calls("start")).toEqual([{ name: "test" }]);
    expect(shell.all("ui-menu")).toEqual([]);
  });

  it("offers Stop and Restart for a running script, not Start", async () => {
    const b = new FakeBackend([dev, test, docs]);
    b.runs.push({ id: "x_7", script: "test", owner: { kind: "person" }, state: "running", pid: 1, startedAt: Date.now() });
    await start(b);
    await rightClick("s:test");
    expect(entries()).toEqual(["Open", "Start (off)", "Restart", "Stop", "Edit", "Delete…"]);
    await send(item("Restart"), "select");
    expect(calls("restart")).toEqual([{ name: "test" }]);
    await rightClick("s:test", ["s:test"]);
    await send(item("Stop"), "select");
    expect(calls("stop")).toEqual([{ run: "x_1" }]);
  });

  it("does not allow one script: it opens the one that needs your OK, where its command is shown", async () => {
    await start(new FakeBackend([dev, test, docs], ["dev", "docs"]));
    await rightClick("s:test");
    expect(entries()).toEqual(["Open", "Start (off)", "Restart (off)", "Stop (off)", "Review and allow…", "Edit", "Delete…"]);
    await send(item("Review and allow…"), "select");
    expect(calls("allow")).toEqual([]);
    expect(shell.text()).toContain("test needs your OK before it can run");
    expect(shell.byText("ui-button", "Allow")).toBeTruthy();
  });

  it("opens the script, and edits it in the form", async () => {
    await start();
    await rightClick("s:test");
    await send(item("Open"), "select");
    expect(heading()).toBe("test");
    await rightClick("s:docs");
    await send(item("Edit"), "select");
    expect(shell.find("ui-text-field", (n) => n.props.label === "Command").props.value).toBe("mkdocs serve");
    expect(shell.sent("navigate").at(-1)).toMatchObject({ query: { script: "docs" } });
  });

  it("asks before deleting, as the head's Delete does", async () => {
    await start();
    await rightClick("s:test");
    await send(item("Delete…"), "select");
    expect(calls("delete")).toEqual([]);
    const dialog = shell.one("ui-confirm");
    expect(dialog.props.title).toBe("Delete test?");
    await send(dialog, "confirm");
    expect(calls("delete")).toEqual([{ name: "test", version: "1" }]);
  });

  it("goes when it is closed, and choosing nothing does nothing", async () => {
    await start();
    await rightClick("s:test");
    await send(shell.one("ui-menu"), "close", { reason: "escape" });
    expect(shell.all("ui-menu")).toEqual([]);
    expect(shell.calls.map((c) => c.handler).filter((h) => h !== "scripts")).toEqual([]);
  });

  it("offers New script off the rows", async () => {
    await start();
    await send(list(), "contextmenu", { x: 10, y: 300, via: "mouse" });
    expect(entries()).toEqual(["New script"]);
    await send(item("New script"), "select");
    expect(shell.find("ui-text-field", (n) => n.props.label === "Name")).toBeTruthy();
  });
});

describe("the menu of a selection", () => {
  it("acts on all of it, with the entries of one script greyed", async () => {
    const b = new FakeBackend([dev, test, docs]);
    b.runs.push({ id: "x_7", script: "docs", owner: { kind: "person" }, state: "running", pid: 1, startedAt: Date.now() });
    await start(b);
    await select("s:docs", KEYS, { shift: true, anchor: 0 });
    await rightClick("s:test", KEYS);
    expect(shell.one("ui-menu").props.label).toBe("Actions of 3 scripts");
    expect(entries()).toEqual(["Open (off)", "Start 2 scripts", "Restart 1 script", "Stop 1 script", "Edit (off)", "Delete 3 scripts…"]);
    await send(item("Start 2 scripts"), "select");
    expect(calls("start")).toEqual([{ name: "dev" }, { name: "test" }]);
    expect(heading()).toBe("3 scripts selected");
  });

  it("allows at once every selected script that needs your OK, and offers it only then", async () => {
    await start(new FakeBackend([dev, test, docs], ["dev"]));
    await select("s:docs", KEYS, { shift: true, anchor: 0 });
    await rightClick("s:test", KEYS);
    expect(entries()).toEqual(["Open (off)", "Start 1 script", "Restart (off)", "Stop (off)", "Allow 2 scripts", "Edit (off)", "Delete 3 scripts…"]);
    await send(item("Allow 2 scripts"), "select");
    expect(calls("allow").map((c) => c.name)).toEqual(["test", "docs"]);
    expect(calls("allow").every((c) => typeof c.digest === "string")).toBe(true);
    expect(shell.all("ui-callout")).toEqual([]);
    expect(failures()).toEqual([]);
    expect(heading()).toBe("3 scripts selected");
    await rightClick("s:test", KEYS);
    expect(entries()).toEqual(["Open (off)", "Start 3 scripts", "Restart (off)", "Stop (off)", "Edit (off)", "Delete 3 scripts…"]);
  });

  it("allows them from the selection's button too, which goes once none needs your OK", async () => {
    await start(new FakeBackend([dev, test, docs], ["dev"]));
    await select("s:docs", ["s:test", "s:docs"], { ctrl: true });
    await act("Allow 2 scripts");
    expect(calls("allow").map((c) => c.name)).toEqual(["test", "docs"]);
    expect(actions().map((i) => i.label).filter((t) => t.startsWith("Allow"))).toEqual([]);
    expect(action("Start 2 scripts").disabled).not.toBe(true);
  });

  it("says which script was not allowed because its line changed since the list was read", async () => {
    await start(new FakeBackend([dev, test, docs], ["dev"]));
    await select("s:docs", ["s:test", "s:docs"], { ctrl: true });
    backend.scripts[1] = { ...test, command: "cargo test --all" };
    await rightClick("s:test", ["s:test", "s:docs"]);
    await send(item("Allow 2 scripts"), "select");
    expect(calls("allow").map((c) => c.name)).toEqual(["test"]);
    // An Allow is never repeated by Retry: the line may have changed again.
    const [told] = failures();
    expect(told).toMatchObject({ id: "runner-tab-act-allow", text: "test was not allowed: the scripts file changed since it was shown. The list is up to date now: look again." });
    expect(told?.action).toBeUndefined();
  });

  it("deletes each script after one question, from the file's version as it moves", async () => {
    const b = new FakeBackend([dev, test, docs]);
    b.runs.push({ id: "x_7", script: "test", owner: { kind: "person" }, state: "running", pid: 1, startedAt: Date.now() });
    await start(b);
    await select("s:test", ["s:dev", "s:test"], { ctrl: true });
    await rightClick("s:dev", ["s:dev", "s:test"]);
    await send(item("Delete 2 scripts…"), "select");
    const dialog = shell.one("ui-confirm");
    expect(dialog.props).toMatchObject({ title: "Delete 2 scripts?", confirmLabel: "Stop and delete" });
    expect(dialog.props.text).toContain("Removes dev and test from .papote/runner/runner.json.");
    expect(shell.textOf(dialog)).toContain("1 is running: Delete stops it first.");
    await send(dialog, "confirm");
    expect(calls("delete")).toEqual([{ name: "dev", version: "1" }, { name: "test", version: "2" }]);
    expect(shell.all("ui-confirm")).toEqual([]);
    expect(list().props.count).toBe(1);
    expect(heading()).toBe("docs");
  });

  it("stops at the first script the file refuses, since the next would be refused too", async () => {
    await start();
    await select("s:test", ["s:dev", "s:test"], { ctrl: true });
    await rightClick("s:dev", ["s:dev", "s:test"]);
    await send(item("Delete 2 scripts…"), "select");
    backend.version = 5;
    await send(shell.one("ui-confirm"), "confirm");
    expect(calls("delete")).toEqual([{ name: "dev", version: "1" }]);
    const [told] = failures();
    expect(told).toMatchObject({ id: "runner-tab-act-delete", text: "dev was not deleted: the scripts file changed since it was shown. The list is up to date now: look again." });
    expect(told?.action).toBeUndefined();
  });

  it("is the row's alone for a right-click outside the selection", async () => {
    await start();
    await select("s:test", ["s:dev", "s:test"], { ctrl: true });
    await rightClick("s:docs", ["s:dev", "s:test"]);
    expect(shell.one("ui-menu").props.label).toBe("Actions of docs");
    await send(item("Start"), "select");
    expect(calls("start")).toEqual([{ name: "docs" }]);
  });
});

describe("the list's keys", () => {
  const mods = { ctrl: false, shift: false, alt: false, meta: false };

  it("opens the menu of the selection on the Menu key, and of the focused row when nothing is selected", async () => {
    await start();
    await select("s:test", ["s:dev", "s:test"], { ctrl: true });
    await send(list(), "contextmenu", { key: "s:docs", index: 2, x: 0, y: 84, via: "key" });
    expect(shell.one("ui-menu").props.label).toBe("Actions of 2 scripts");
    await send(shell.one("ui-menu"), "close", { reason: "escape" });
    await select("s:dev", [], { ctrl: true });
    await send(list(), "contextmenu", { key: "s:docs", index: 2, x: 0, y: 84, via: "key" });
    expect(shell.one("ui-menu").props.label).toBe("Actions of docs");
    // What the menu acts on is drawn selected.
    expect(list().props.selected).toEqual(["s:docs"]);
  });

  it("asks to delete the selection on Delete, and nothing without the answer", async () => {
    await start();
    await select("s:test", ["s:dev", "s:test"], { ctrl: true });
    await send(list(), "key", { name: "Delete", mods, key: "s:test", index: 1 });
    expect(shell.one("ui-confirm").props.title).toBe("Delete 2 scripts?");
    await send(shell.one("ui-confirm"), "close", { reason: "button" });
    expect(calls("delete")).toEqual([]);
    expect(shell.all("ui-confirm")).toEqual([]);
  });
});
