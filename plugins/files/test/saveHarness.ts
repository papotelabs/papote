// What the tests of saving share (autoSaveFlush.test.ts, saveNewerEdits.test.ts, saveBound.test.ts,
// saveEnds.test.ts):
// the tab view (views/tab.ts) started against a stand-in shell (fakeShell.ts) with the backend's
// auto save options, the clock taken by the test, and the words to say what the person and the
// editor do. `ended` is each test's last word: no refused record, no view error.

import { expect, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

export const s = strings("en");
const FILES = ["a.txt", "b.txt", "c.txt", "README.md"];
export const AFTER_DELAY = { autoSave: "afterDelay", autoSaveDelayMs: 1000 };
export const OFF = { autoSave: "off", autoSaveDelayMs: 1000 };
export const READY = { version: "v1", mode: "buffer", lines: 3, eol: "\n", encoding: "utf-8" };

export let shell: FakeShell;
export type Node = ReturnType<FakeShell["find"]>;

/** The view's `init`; sent again with another `worktree`, the address shows that root. */
export const init = (worktree: string | null) => ({
  t: "init", api: 1, slot: "shell.tab", context: { tab: "files", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular", worktree,
});

/** Lets the view and the stand-in shell finish, on the fake clock once the test took it. */
export async function settled(): Promise<void> {
  if (!vi.isFakeTimers()) return shell.settle();
  for (let i = 0; i < 20; i += 1) await vi.advanceTimersByTimeAsync(1);
}

/** Starts the view with the backend's `options` (null: `editor.options` fails), then takes the clock. Every root has the same files. */
export async function start(options: Record<string, unknown> | null): Promise<void> {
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

/** After each test: the real clock back, nothing refused, no view error, the view closed. */
export async function ended(): Promise<void> {
  vi.useRealTimers();
  try {
    expect(shell.refused).toEqual([]);
    expect(sent("error")).toEqual([]);
  } finally {
    shell.post({ t: "dispose" });
    await shell.settle();
  }
}

/** The address names `path`. */
export async function open(path: string, query: Record<string, string> = {}): Promise<void> {
  shell.post({ t: "context", context: { tab: "files", path: [path], query } });
  await settled();
}

export async function on(node: Node, name: string, payload: unknown): Promise<void> {
  shell.event(node, name, payload);
  await settled();
}

/** An item of an editor tab's menu, on the tab of `path`. */
export async function menu(action: string, path: string): Promise<void> {
  shell.post({ t: "view-event", name: "action", data: { action, path, dir: false } });
  await settled();
}

export const editor = () => shell.find("ui-code-editor");
/** The editor's box: its `blur` is focus leaving the editor. */
export const bodyOf = (node: Node) => shell.find("ui-stack", (n) => n.children.includes(node.id));
export const shownDoc = () => shell.all("ui-code-editor").map((n) => n.props.doc);
export const strip = () => shell.find("ui-tabs", (n) => n.props.label === s.t("tabsLabel"));
export const tabs = () => shell.all("ui-tabs").filter((n) => n.props.label === s.t("tabsLabel")).flatMap((n) => n.children.map((id) => shell.nodes.get(id)?.props ?? {}));
export const keys = () => tabs().map((t) => t.key);
export const dot = (key: string) => tabs().find((t) => t.key === key)?.dot;
const dialogOf = (name: string) => shell.all("ui-dialog").find((d) => d.props.open === true && d.props.title === s.t("closeTitle", { name }));
/** Whether "Save changes to `name`?" is asked. */
export const asking = (name = "a.txt") => dialogOf(name) !== undefined;

/** Presses the button `label` of the dialog that asks about `name`. */
export async function press(label: string, name = "a.txt"): Promise<void> {
  const dialog = dialogOf(name);
  const button = dialog && [...shell.walk(dialog.id)].find((n) => n.tag === "ui-button" && shell.text(n) === label);
  if (!button) throw new Error(`no button ${label} in a dialog that asks about ${name}`);
  await on(button, "press", {});
}

export function sent<T>(t: string): T[] {
  return shell.messages.filter((m) => (m as { t?: string }).t === t) as T[];
}
export const commands = (name: string) => sent<{ name: string; node: string }>("command").filter((m) => m.name === name).map((m) => m.node);
export const toasts = (text: string) => sent<{ text?: string }>("toast").filter((m) => m.text === text).length;

/** Opens `path`, loaded, and types in it (revision 1): an unsaved edit, whose delayed save waits when auto save is after a delay. */
export async function typed(path = "a.txt"): Promise<Node> {
  await open(path, path.endsWith(".md") ? { view: "text" } : {});
  const node = editor();
  const before = commands("save.run");
  await on(node, "ready", READY);
  await on(node, "dirty", { dirty: true, rev: 1 });
  await on(node, "change", { rev: 1, lines: 3 });
  expect(commands("save.run")).toEqual(before);
  return node;
}
