// What the Runner tab (views/tab.ts, kept.ts) keeps of what the person left: the form open with
// what is typed, several scripts selected, Run or History in the address, and the elements whose
// own state the shell keeps. Each test leaves the tab, starts a new one on the same kept values (a
// tab switch stops the view's worker) and sees it drawn as it was left.

import { afterEach, describe, expect, it, vi } from "vitest";
import { readForm, readLogOptions, readRows } from "../views/keptModel.ts";
import { FakeBackend, type FakeScript } from "./backend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadTab.ts";

let shell: FakeShell;
let backend: FakeBackend;

const dev: FakeScript = { name: "dev", command: "pnpm dev", cwd: "web" };
const test: FakeScript = { name: "test", command: "cargo test" };
const docs: FakeScript = { name: "docs", command: "mkdocs serve" };

/** Opens the tab on `kept` (the values Papote holds for the view) and the address `query`. */
async function open(query: Record<string, string> = {}, kept: Map<string, unknown> = new Map(), b = backend): Promise<void> {
  backend = b;
  shell = new FakeShell(backend.handlers());
  for (const [k, v] of kept) shell.kept.set(k, v);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** Leaves the tab (its worker is stopped) and opens it again on what it kept, at `query`. */
async function reopen(query: Record<string, string> = {}): Promise<void> {
  // What is typed is written once the view is disposed: read the store after.
  shell.post({ t: "dispose" });
  await shell.settle();
  await open(query, new Map(shell.kept));
}

async function send(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const field = (label: string): Node => shell.find("ui-text-field", (n) => n.props.label === label);
const fields = (): Node[] => shell.all("ui-text-field");
const heading = (): string => String((shell.all("ui-page-header").at(-1) as Node).props.title);

async function press(label: string): Promise<void> {
  const bar = shell.find("ui-page-toolbar", (b) => ((b.props.items ?? []) as { label: string }[]).some((i) => i.label === label));
  await send(bar, "press", { key: ((bar.props.items ?? []) as { key: string; label: string }[]).find((i) => i.label === label)?.key });
}

afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
});

describe("the form left open", () => {
  it("comes back with what was typed, and is no longer kept once cancelled", async () => {
    await open({}, new Map(), new FakeBackend([dev, test]));
    await press("New script");
    await send(field("Name"), "input", { value: "docs" });
    await send(field("Folder"), "input", { value: "site" });
    await send(shell.one("ui-kv-editor"), "change", { entries: [{ name: "PORT", value: "8000" }] });
    await send(shell.one("ui-checkbox"), "change", { checked: true });
    await reopen();
    expect(heading()).toBe("New script");
    expect([field("Name").props.value, field("Command").props.value, field("Folder").props.value]).toEqual(["docs", "", "site"]);
    // The name comes back; a value is never kept, so a new script's comes back empty.
    expect(shell.one("ui-kv-editor").props.entries).toEqual([{ name: "PORT", value: "" }]);
    expect(shell.one("ui-checkbox").props.checked).toBe(true);
    // Nothing was saved by coming back.
    expect(shell.calls.filter((c) => c.handler === "save")).toEqual([]);
    await send(shell.byText("ui-button", "Cancel"));
    expect(shell.kept.has("tab.form")).toBe(false);
    await reopen();
    expect(fields()).toEqual([]);
  });

  it("keeps the environment's names, never their values; an Edit form takes them again from the script", async () => {
    const secretish = ["s3cr3t", "value", "typed"].join("-");
    const withEnv: FakeScript = { ...dev, env: { API: "saved-one" } };
    await open({ script: "dev" }, new Map(), new FakeBackend([withEnv, test]));
    await press("Edit dev");
    await send(shell.one("ui-kv-editor"), "change", { entries: [{ name: "API", value: secretish }, { name: "EXTRA", value: secretish }] });
    shell.post({ t: "dispose" });
    await shell.settle();
    const stored = JSON.stringify([...shell.kept]);
    expect(stored.includes("EXTRA")).toBe(true);
    expect(stored.includes(secretish)).toBe(false);
    await open({ script: "dev" }, new Map(shell.kept), backend);
    expect(heading()).toBe("Edit dev");
    expect(shell.one("ui-kv-editor").props.entries).toEqual([{ name: "API", value: "saved-one" }, { name: "EXTRA", value: "" }]);
    expect(shell.calls.filter((c) => c.handler === "save")).toEqual([]);
  });

  it("is no longer kept once saved", async () => {
    await open({}, new Map(), new FakeBackend([dev]));
    await press("New script");
    await send(field("Name"), "input", { value: "docs" });
    await send(field("Command"), "input", { value: "mkdocs serve" });
    await send(shell.byText("ui-button", "Save"));
    expect(shell.calls.filter((c) => c.handler === "save")).toHaveLength(1);
    await reopen({ script: "docs" });
    expect(fields()).toEqual([]);
    expect(shell.kept.has("tab.form")).toBe(false);
  });

  it("brings an Edit form back on its script only, and drops it when the script is gone or another is shown", async () => {
    await open({ script: "dev" }, new Map(), new FakeBackend([dev, test]));
    await press("Edit dev");
    await send(field("Command"), "input", { value: "pnpm dev --host" });
    await reopen({ script: "dev" });
    expect(heading()).toBe("Edit dev");
    expect(field("Command").props.value).toBe("pnpm dev --host");
    // Another script shown: the draft is not drawn on it, and goes.
    await reopen({ script: "test" });
    expect(fields()).toEqual([]);
    expect(shell.kept.has("tab.form")).toBe(false);
    // A draft of a script no longer in the file goes too.
    const kept = new Map<string, unknown>([["tab.form", { editing: "gone", name: "gone", line: "x", cwd: "", worktree: false, envNames: [] }]]);
    await open({ script: "gone" }, kept, new FakeBackend([dev, test]));
    expect(fields()).toEqual([]);
    expect(shell.kept.has("tab.form")).toBe(false);
  });
});

describe("several scripts selected", () => {
  it("come back selected, less those gone; one alone keeps nothing", async () => {
    await open({}, new Map(), new FakeBackend([dev, test, docs]));
    const list = shell.one("ui-list");
    await send(list, "select", { key: "s:test", index: 1, via: "click", mods: { ctrl: true, shift: false, alt: false }, selected: ["s:dev", "s:test"] });
    expect(heading()).toBe("2 scripts selected");
    await reopen();
    expect(heading()).toBe("2 scripts selected");
    expect(shell.one("ui-list").props.selected).toEqual(["s:dev", "s:test"]);
    // test is gone from the file: dev alone is left, shown as the one script.
    backend.scripts.splice(1, 1);
    await reopen();
    expect(heading()).not.toContain("selected");
    expect(shell.kept.has("tab.selected")).toBe(false);
  });
});

describe("Run and History in the address", () => {
  it("says History, so it comes back; Run drops it, with the past run", async () => {
    await open({ script: "dev" }, new Map(), new FakeBackend([dev, test]));
    await send(shell.one("ui-tabs"), "select", { key: "history" });
    expect(shell.sent("navigate").at(-1)).toMatchObject({ query: { script: "dev", view: "history" } });
    await reopen({ script: "dev", view: "history" });
    expect(shell.one("ui-tab", { key: "history" }).props.current).toBe(true);
    await send(shell.one("ui-tabs"), "select", { key: "run" });
    expect((shell.sent("navigate").at(-1) as { query?: unknown }).query).toEqual({ script: "dev" });
    // An address with no view opens Run, even after History was shown.
    await reopen({ script: "dev" });
    expect(shell.one("ui-tab", { key: "run" }).props.current).toBe(true);
  });
});

describe("what the shell keeps itself", () => {
  it("names the splitter and the list, so their size and scroll come back", async () => {
    await open({}, new Map(), new FakeBackend([dev, test]));
    expect(shell.one("ui-splitter").props.keep).toBe("scripts");
    expect(shell.one("ui-list").props.keep).toBe("scripts");
  });
});

describe("the logs' wrap and time column", () => {
  it("are the person's last choice, for a log drawn again", async () => {
    const b = new FakeBackend([dev]);
    b.runs.push({ id: "x_7", script: "dev", owner: { kind: "person" }, state: "running", pid: 18244, startedAt: Date.now() - 5000 });
    await open({ script: "dev" }, new Map(), b);
    expect(shell.one("ui-log").props).toMatchObject({ wrap: true, timestamps: "time" });
    await send(shell.one("ui-log"), "options", { wrap: false, timestamps: "elapsed", lineNumbers: false });
    expect(shell.kept.get("log.options")).toEqual({ wrap: false, timestamps: "elapsed" });
    await reopen({ script: "dev" });
    expect(shell.one("ui-log").props).toMatchObject({ wrap: false, timestamps: "elapsed" });
  });
});

describe("what is read back", () => {
  it("takes a form, rows and log options as kept, and nothing else", () => {
    const form = { editing: null, name: "a", line: "b", cwd: "", worktree: false, envNames: ["K"] };
    expect(readForm(form)).toEqual(form);
    expect(readForm({ ...form, editing: 3 })).toBeUndefined();
    expect(readForm({ ...form, envNames: [["K", "v"]] })).toBeUndefined();
    expect(readForm({ ...form, worktree: "yes" })).toBeUndefined();
    expect(readForm({ ...form, line: "x".repeat(5000) })).toBeUndefined();
    // An older kept draft, which held the values, is not read back.
    expect(readForm({ editing: null, draft: { name: "a", line: "b", cwd: "", env: [["K", "v"]], worktree: false } })).toBeUndefined();
    expect(readForm("form")).toBeUndefined();
    expect(readLogOptions({ wrap: false, timestamps: "elapsed" })).toEqual({ wrap: false, timestamps: "elapsed" });
    expect(readLogOptions({ wrap: "no", timestamps: "time" })).toBeUndefined();
    expect(readLogOptions({ wrap: true, timestamps: "date" })).toBeUndefined();
    expect(readRows(["s:a", "s:a", "s:b"])).toEqual(["s:a", "s:b"]);
    expect(readRows([1])).toBeUndefined();
    expect(readRows(Array.from({ length: 201 }, (_, i) => `s:${i}`))).toBeUndefined();
  });
});
