// Auto save after a delay when the file goes before the delay is up (views/paneSave.ts,
// filePane.ts, openFiles.ts), run in the tab view against a stand-in shell (fakeShell.ts): the
// save that waits is carried out while the editor is still there, and the pane moves on once it
// ended. Closing a tab asks only when the save left edits unsaved. The clock is the test's.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FLUSH_WAIT_MS } from "../views/paneSave.ts";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";

const s = strings("en");
const FILES = ["a.txt", "b.txt", "c.txt", "README.md"];
const AFTER_DELAY = { autoSave: "afterDelay", autoSaveDelayMs: 1000 };
const READY = { version: "v1", mode: "buffer", lines: 3, eol: "\n", encoding: "utf-8" };

let shell: FakeShell;
type Node = ReturnType<FakeShell["find"]>;

const init = (worktree: string | null) => ({
  t: "init", api: 1, slot: "shell.tab", context: { tab: "files", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular", worktree,
});

/** Lets the view and the stand-in shell finish, on the fake clock once the test took it. */
async function settled(): Promise<void> {
  if (!vi.isFakeTimers()) return shell.settle();
  for (let i = 0; i < 20; i += 1) await vi.advanceTimersByTimeAsync(1);
}

/** Starts the view with the backend's `options` (null: `editor.options` fails), then takes the clock. */
async function start(options: Record<string, unknown> | null): Promise<void> {
  shell = new FakeShell({
    "tree.list": () => ({ path: "", entries: FILES.map((name) => ({ name, dir: false, size: 10 })) }),
    "file.info": ({ path }) => ({ path, size: 10, binary: false, tooLarge: false, maxOpenMB: 8 }),
    "editor.options": () => (options === null ? Promise.reject(new Error("the backend is not there")) : { liveDebounceMs: 300, liveMaxKB: 1024, ...options }),
    "editor.open": () => ({ version: "v2", size: 10, lines: 1, eol: "\n", encoding: "utf-8", mode: "buffer", text: "# Saved\n" }),
    "editor.version": () => ({ version: "v1" }),
    "editor.dirty": () => ({}),
    "editor.proposals": () => ({ proposals: [] }),
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.post(init(null));
  await shell.settle();
  vi.useFakeTimers();
}

/** The address names `path`; its editor, once drawn, says it is loaded. */
async function open(path: string, query: Record<string, string> = {}): Promise<void> {
  shell.post({ t: "context", context: { tab: "files", path: [path], query } });
  await settled();
}

async function on(node: Node, name: string, payload: unknown): Promise<void> {
  shell.event(node, name, payload);
  await settled();
}

const editor = () => shell.find("ui-code-editor");
const shownDoc = () => shell.all("ui-code-editor").map((n) => n.props.doc);
const strip = () => shell.find("ui-tabs", (n) => n.props.label === s.t("tabsLabel"));
const tabs = () => shell.all("ui-tabs").filter((n) => n.props.label === s.t("tabsLabel")).flatMap((n) => n.children.map((id) => shell.nodes.get(id)?.props ?? {}));
const dot = (key: string) => tabs().find((t) => t.key === key)?.dot;
const asking = () => shell.all("ui-dialog").some((d) => d.props.open === true && d.props.title === s.t("closeTitle", { name: "a.txt" }));

function sent<T>(t: string): T[] {
  return shell.messages.filter((m) => (m as { t?: string }).t === t) as T[];
}
const commands = (name: string) => sent<{ name: string; node: string }>("command").filter((m) => m.name === name).map((m) => m.node);
const toasts = (text: string) => sent<{ text?: string }>("toast").filter((m) => m.text === text).length;

/** Opens a.txt, loaded, and types in it: an unsaved edit whose delayed save waits. */
async function typed(): Promise<Node> {
  await open("a.txt");
  const a = editor();
  await on(a, "ready", READY);
  await on(a, "dirty", { dirty: true, rev: 1 });
  await on(a, "change", { rev: 1, lines: 3 });
  expect(commands("save.run")).toEqual([]);
  return a;
}

afterEach(async () => {
  vi.useRealTimers();
  try {
    expect(shell.refused).toEqual([]);
    expect(sent("error")).toEqual([]);
  } finally {
    shell.post({ t: "dispose" });
    await shell.settle();
  }
});

describe("another file before the delay is up", () => {
  it("saves the file left, then shows the other: no unsaved mark, no Saved toast, no second save", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    await open("b.txt");
    // The save runs in the editor of the file left, still in the tree to hear how it ends.
    expect(commands("save.run")).toEqual([a.id]);
    expect(shownDoc()).toEqual(["a.txt"]);
    await on(a, "saved", { version: "v2", rev: 1 });
    expect(shownDoc()).toEqual(["b.txt"]);
    expect(dot("a.txt")).toBe(false);
    // Saved, so its document is closed as a clean one's is.
    expect(commands("doc.close")).toEqual([a.id]);
    expect(toasts(s.t("saved", { name: "a.txt" }))).toBe(0);
    await vi.advanceTimersByTimeAsync(2000);
    expect(commands("save.run")).toEqual([a.id]);
  });

  it("a refused save keeps the edits and their mark, and is not tried again when the file is shown again", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    await open("b.txt");
    await on(a, "conflict", { theirs: "v9" });
    expect(shownDoc()).toEqual(["b.txt"]);
    expect(dot("a.txt")).toBe(true);
    expect(commands("doc.close")).toEqual([]);
    await open("a.txt");
    await on(editor(), "ready", READY);
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await vi.advanceTimersByTimeAsync(2000);
    expect(commands("save.run")).toEqual([a.id]);
  });

  it("waits for the save at most FLUSH_WAIT_MS: the other file then shows, the edits kept", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    await open("b.txt");
    expect(shownDoc()).toEqual(["a.txt"]);
    await vi.advanceTimersByTimeAsync(FLUSH_WAIT_MS);
    await settled();
    expect(shownDoc()).toEqual(["b.txt"]);
    expect(dot("a.txt")).toBe(true);
    expect(commands("save.run")).toEqual([a.id]);
    expect(commands("doc.close")).toEqual([]);
  });

  it("the file asked for last is the one shown once the save ended", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    await open("b.txt");
    await open("c.txt");
    expect(shownDoc()).toEqual(["a.txt"]);
    await on(a, "saved", { version: "v2", rev: 1 });
    expect(shownDoc()).toEqual(["c.txt"]);
    expect(commands("save.run")).toEqual([a.id]);
  });

  it("asked for again while its save runs, the file stays", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    await open("b.txt");
    await open("a.txt");
    await on(a, "saved", { version: "v2", rev: 1 });
    expect(shownDoc()).toEqual(["a.txt"]);
    expect(editor().id).toBe(a.id);
  });

  it("a save already running (Ctrl S) is waited for too", async () => {
    await start({ autoSave: "off", autoSaveDelayMs: 1000 });
    const a = await typed();
    await on(a, "save", { rev: 1 });
    await open("b.txt");
    expect(shownDoc()).toEqual(["a.txt"]);
    await on(a, "saved", { version: "v2", rev: 1 });
    expect(shownDoc()).toEqual(["b.txt"]);
    expect(dot("a.txt")).toBe(false);
    expect(commands("save.run")).toEqual([a.id]);
  });

  it("another root: the save goes to the editor of the root left, before the root changes", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    const [doc, source] = [a.props.doc, a.props.source];
    shell.post(init("fix-x"));
    await settled();
    expect(commands("save.run")).toEqual([a.id]);
    expect([a.props.doc, a.props.source]).toEqual([doc, source]);
    expect(doc).toBe("a.txt");
    expect(shell.calls.some((c) => c.args.folder === "fix-x")).toBe(false);
    await on(a, "saved", { version: "v2", rev: 1 });
    await settled();
    expect(shell.calls.some((c) => c.args.folder === "fix-x")).toBe(true);
    expect(commands("save.run")).toEqual([a.id]);
  });
});

describe("Rendered before the delay is up", () => {
  it("saves first, then draws the file as saved, without the unsaved note", async () => {
    await start(AFTER_DELAY);
    await open("README.md", { view: "text" });
    const md = editor();
    await on(md, "ready", READY);
    await on(md, "dirty", { dirty: true, rev: 1 });
    await on(md, "change", { rev: 1, lines: 3 });
    await on(shell.find("ui-segmented"), "change", { value: "rendered" });
    expect(commands("save.run")).toEqual([md.id]);
    expect(shell.all("ui-markdown")).toEqual([]);
    await on(md, "saved", { version: "v2", rev: 1 });
    expect(shell.all("ui-code-editor")).toEqual([]);
    expect(shell.all("ui-markdown").length).toBe(1);
    expect(shell.all("ui-text").some((n) => shell.text(n) === s.t("renderedUnsaved"))).toBe(false);
  });
});

describe("closing the tab before the delay is up", () => {
  it("saves, then closes without asking", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    await on(strip(), "close", { key: "a.txt" });
    expect(commands("save.run")).toEqual([a.id]);
    expect(asking()).toBe(false);
    expect(tabs().map((t) => t.key)).toEqual(["a.txt"]);
    await on(a, "saved", { version: "v2", rev: 1 });
    expect(asking()).toBe(false);
    expect(tabs()).toEqual([]);
    expect(shell.all("ui-code-editor")).toEqual([]);
  });

  it("still asks when the save is refused: the disk changed", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    await on(strip(), "close", { key: "a.txt" });
    await on(a, "conflict", { theirs: "v9" });
    expect(asking()).toBe(true);
    expect(tabs().map((t) => t.key)).toEqual(["a.txt"]);
    expect(dot("a.txt")).toBe(true);
  });

  it("still asks when the save fails", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    await on(strip(), "close", { key: "a.txt" });
    await on(a, "error", { code: "save-failed", message: "the disk is full" });
    expect(asking()).toBe(true);
    expect(toasts(s.t("saveFailed", { name: "a.txt", reason: "the disk is full" }))).toBe(1);
    expect(commands("save.run")).toEqual([a.id]);
  });

  it("explicit off: nothing is saved, and closing asks at once", async () => {
    await start({ autoSave: "off", autoSaveDelayMs: 1000 });
    await typed();
    await vi.advanceTimersByTimeAsync(2000);
    await on(strip(), "close", { key: "a.txt" });
    expect(commands("save.run")).toEqual([]);
    expect(asking()).toBe(true);
  });
});

describe("what auto save needs to know first", () => {
  it("no options from the backend: nothing is saved by itself, on a switch or after the delay", async () => {
    await start(null);
    await typed();
    await vi.advanceTimersByTimeAsync(2000);
    await open("b.txt");
    expect(shownDoc()).toEqual(["b.txt"]);
    expect(commands("save.run")).toEqual([]);
    expect(dot("a.txt")).toBe(true);
  });

  it("unsaved edits found by a new view (the tab left before their save ran) are saved after the delay", async () => {
    await start(AFTER_DELAY);
    await open("a.txt");
    const a = editor();
    await on(a, "ready", READY);
    await on(a, "dirty", { dirty: true, rev: 4 });
    expect(commands("save.run")).toEqual([]);
    await vi.advanceTimersByTimeAsync(1000);
    await settled();
    expect(commands("save.run")).toEqual([a.id]);
  });

  it("focus leaving the editor carries out the save that waits", async () => {
    await start(AFTER_DELAY);
    const a = await typed();
    const body = shell.find("ui-stack", (n) => n.children.includes(a.id));
    await on(body, "blur", {});
    expect(commands("save.run")).toEqual([a.id]);
    await on(a, "saved", { version: "v2", rev: 1 });
    await on(body, "blur", {});
    await vi.advanceTimersByTimeAsync(2000);
    expect(commands("save.run")).toEqual([a.id]);
  });

  it("a file opened read-only for a line too long is never saved by itself: not after the delay, on a blur or on a switch", async () => {
    await start(AFTER_DELAY);
    await open("a.txt");
    const a = editor();
    await on(a, "ready", { ...READY, readOnly: true, readOnlyReason: "long-line" });
    await on(a, "dirty", { dirty: true, rev: 1 });
    await on(a, "change", { rev: 1, lines: 3 });
    await vi.advanceTimersByTimeAsync(2000);
    await on(shell.find("ui-stack", (n) => n.children.includes(a.id)), "blur", {});
    await open("b.txt");
    expect(shownDoc()).toEqual(["b.txt"]);
    expect(commands("save.run")).toEqual([]);
    expect(dot("a.txt")).toBe(true);
  });
});
