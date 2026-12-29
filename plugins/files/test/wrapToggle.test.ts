// The Wrap lines toggle of the file pane's header (views/paneHead.ts, editorExtensions.ts,
// filePane.ts): shown for a file in the text editor only, it turns soft wrapping on and off in the
// editor's `options`, the choice is kept in the view's store (`viewState`) and read back by a new
// view, and the backend's new options keep it.

import { afterEach, describe, expect, it, vi } from "vitest";
import { WRAP_KEY } from "../views/editorExtensions.ts";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");
const LIVE = { liveDebounceMs: 450, liveMaxKB: 64 };
const texts: Record<string, string> = { "a.rs": "fn a() {}\n", "README.md": "# Readme\n" };

let shell: FakeShell;

/** A new view; `kept` is what the store held for the wrap choice, `options` what `editor.options` answers. */
async function start(kept?: boolean, options: unknown = LIVE): Promise<void> {
  shell = new FakeShell({
    "tree.list": ({ path }) => ({ path, entries: [{ name: "README.md", dir: false, size: 10 }, { name: "a.rs", dir: false, size: 10 }] }),
    "file.info": ({ path }) => ({ path, size: 10, binary: false, tooLarge: false, maxOpenMB: 8 }),
    "editor.options": () => options,
    "editor.open": ({ path }) => ({ version: "v1", size: 10, lines: 1, eol: "\n", encoding: "utf-8", mode: "buffer", text: texts[String(path)] }),
  });
  if (kept !== undefined) shell.state.set(WRAP_KEY, kept);
  shell.install();
  vi.spyOn(console, "warn").mockImplementation(() => {});
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
}

async function open(file: string): Promise<void> {
  shell.post({ t: "context", context: { tab: "files", path: [file], query: {} } });
  await shell.settle();
}

async function close(): Promise<void> {
  shell.post({ t: "dispose" });
  await shell.settle();
}

const editor = () => shell.find("ui-code-editor");
/** The toolbar of the file pane's header (the explorer has one too). */
const toolbar = () => shell.find("ui-page-toolbar", (n) => n.props.label === s.t("fileActions"));
const items = () => (toolbar().props.items as { key: string; label: string; icon?: string; pressed?: boolean; iconOnly?: boolean }[]);
const wrapItem = () => items().find((i) => i.key === "wrap");

async function press(): Promise<void> {
  shell.event(toolbar(), "press", { key: "wrap" });
  await shell.settle();
}

afterEach(async () => {
  await close();
  vi.restoreAllMocks();
});

describe("the Wrap lines toggle", () => {
  it("is shown for a text file only, off at first, and never for Rendered Markdown", async () => {
    await start();
    expect(wrapItem()).toBeUndefined();
    await open("a.rs");
    expect(wrapItem()).toMatchObject({ label: s.t("wrapLines"), icon: "wrap-text", iconOnly: true, pressed: false });
    expect(items().map((i) => i.key)).toEqual(["wrap", "refresh"]);
    await open("README.md");
    expect(wrapItem()).toBeUndefined();
    expect(items().map((i) => i.key)).toEqual(["refresh"]);
  });

  it("turns wrapping on and off in the editor's options, keeping the live ones, and remembers the choice", async () => {
    await start();
    await open("a.rs");
    expect(editor().props.options).toEqual(LIVE);
    await press();
    expect(editor().props.options).toEqual({ ...LIVE, wrap: true });
    expect(wrapItem()?.pressed).toBe(true);
    expect(shell.state.get(WRAP_KEY)).toBe(true);
    await press();
    expect(editor().props.options).toEqual(LIVE);
    expect(wrapItem()?.pressed).toBe(false);
    expect(shell.state.get(WRAP_KEY)).toBe(false);
  });

  it("applies to a new editor and to a new view, from the remembered choice", async () => {
    await start();
    await open("a.rs");
    await press();
    await open("README.md");
    shell.event(shell.find("ui-segmented"), "change", { value: "text" });
    await shell.settle();
    expect(editor().props.options).toEqual({ ...LIVE, wrap: true });
    await close();
    await start(true);
    await open("a.rs");
    expect(editor().props.options).toEqual({ ...LIVE, wrap: true });
    expect(wrapItem()?.pressed).toBe(true);
  });

  it("applies before the backend answered the options, and a backend change keeps it", async () => {
    await start(true, null);
    await open("a.rs");
    expect(editor().props.options).toEqual({ wrap: true });
    shell.post({ t: "view-event", name: "options", data: { liveDebounceMs: 0, liveMaxKB: 2048 } });
    await shell.settle();
    expect(editor().props.options).toEqual({ liveDebounceMs: 0, liveMaxKB: 2048, wrap: true });
  });

  it("turned off with no live options empties the options", async () => {
    await start(true, null);
    await open("a.rs");
    await press();
    expect(editor().props.options).toEqual({});
  });
});
