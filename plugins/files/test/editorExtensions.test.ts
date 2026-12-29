// The editor's extension points in the Files tab (views/editorExtensions.ts, filePane.ts): the
// editor node asks Files' slots with the live options from the backend, a definition opens its
// file at its line, an error that is not a save's is noted once and quietly, and the backend's
// notices `options` and `contributors` reach the editor shown.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EDITOR_EXTENSIONS, isLiveOptions } from "../views/editorExtensions.ts";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");
let shell: FakeShell;

/** Closes the view as the shell closes it: left running, its disk watch polls on a real timer during a later test. */
async function close(): Promise<void> {
  shell.post({ t: "dispose" });
  await shell.settle();
}

async function start(options: unknown = { liveDebounceMs: 450, liveMaxKB: 64 }): Promise<void> {
  if (shell) await close();
  shell = new FakeShell({
    "tree.list": ({ path }) => ({ path, entries: [{ name: "a.rs", dir: false, size: 10 }, { name: "b.rs", dir: false, size: 10 }] }),
    "file.info": ({ path }) => ({ path, size: 10, binary: false, tooLarge: false, maxOpenMB: 8 }),
    "editor.options": () => options,
  });
  shell.install();
  vi.spyOn(console, "warn").mockImplementation(() => {});
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
}

async function open(...path: string[]): Promise<void> {
  shell.post({ t: "context", context: { tab: "files", path, query: {} } });
  await shell.settle();
}

const editor = () => shell.find("ui-code-editor");

async function editorSays(name: string, payload: unknown): Promise<void> {
  shell.event(editor(), name, payload);
  await shell.settle();
}

function sent<T>(t: string): (T & { t: string })[] {
  return shell.messages.filter((m) => (m as { t?: string }).t === t) as (T & { t: string })[];
}

const commands = (name: string) => sent<{ name: string; args?: unknown }>("command").filter((c) => c.name === name);
const toasts = () => sent<{ text: string; options?: { tone?: string } }>("toast");

describe("the editor's extension points", () => {
  beforeEach(async () => {
    await start();
  });

  afterEach(close);

  it("asks Files' slots with the live options from the settings", async () => {
    await open("a.rs");
    expect(editor().props.extensions).toEqual(EDITOR_EXTENSIONS);
    expect(editor().props.options).toEqual({ liveDebounceMs: 450, liveMaxKB: 64 });
  });

  it("takes new options from the notice, and asks again when the contributors change", async () => {
    await open("a.rs");
    shell.post({ t: "view-event", name: "options", data: { liveDebounceMs: 0, liveMaxKB: 2048 } });
    await shell.settle();
    expect(editor().props.options).toEqual({ liveDebounceMs: 0, liveMaxKB: 2048 });
    shell.post({ t: "view-event", name: "contributors", data: {} });
    await shell.settle();
    expect(commands("extend.refresh")).toHaveLength(1);
  });

  it("opens a definition's file at its line", async () => {
    await open("a.rs");
    await editorSays("navigate", { path: "b.rs", line: 7, col: 2 });
    expect(sent<{ path: string[]; query: unknown }>("navigate").at(-1)).toMatchObject({ path: ["b.rs"], query: { line: "7" } });
  });

  it("notes an extension's error once per file, without the save's toast", async () => {
    await open("a.rs");
    await editorSays("error", { code: "-32000", message: "files.editor.diagnostics: refused" });
    await editorSays("error", { code: "bad-answer", message: "editor.live answered something that is not { results }." });
    const said = toasts();
    expect(said).toHaveLength(1);
    expect(said[0]?.text).toContain("files.editor.diagnostics: refused");
    expect(said[0]?.text).not.toBe(s.t("saveFailed", { name: "a.rs", reason: "files.editor.diagnostics: refused" }));
    expect(said[0]?.options?.tone).toBeUndefined();
  });

  it("still says a failed save loudly, after Ctrl S", async () => {
    await open("a.rs");
    await editorSays("dirty", { dirty: true, rev: 2 });
    await editorSays("save", { rev: 2 });
    expect(commands("save.run")).toHaveLength(1);
    await editorSays("error", { code: "transform", message: "fmt failed in the save chain: boom; a.rs was not saved" });
    expect(toasts().at(-1)?.text).toBe(s.t("saveFailed", { name: "a.rs", reason: "fmt failed in the save chain: boom; a.rs was not saved" }));
  });
});

describe("the live options", () => {
  it("are read only when whole numbers", () => {
    expect(isLiveOptions({ liveDebounceMs: 300, liveMaxKB: 1024 })).toBe(true);
    expect(isLiveOptions({ liveDebounceMs: -1, liveMaxKB: 1024 })).toBe(false);
    expect(isLiveOptions({ liveDebounceMs: 300 })).toBe(false);
    expect(isLiveOptions(null)).toBe(false);
  });

  it("carry the Inlay hints setting to the editor when the backend gives it, and only a boolean", async () => {
    expect(isLiveOptions({ liveDebounceMs: 300, liveMaxKB: 1024, inlayHints: false })).toBe(true);
    expect(isLiveOptions({ liveDebounceMs: 300, liveMaxKB: 1024, inlayHints: "no" })).toBe(false);
    await start({ liveDebounceMs: 450, liveMaxKB: 64, inlayHints: false });
    await open("a.rs");
    expect(editor().props.options).toEqual({ liveDebounceMs: 450, liveMaxKB: 64, inlayHints: false });
    shell.post({ t: "view-event", name: "options", data: { liveDebounceMs: 450, liveMaxKB: 64, inlayHints: true } });
    await shell.settle();
    expect(editor().props.options).toEqual({ liveDebounceMs: 450, liveMaxKB: 64, inlayHints: true });
    await close();
  });

  it("are left to the widget when the backend gives none", async () => {
    await start(null);
    await open("a.rs");
    expect(editor().props.options).toBeUndefined();
    expect(editor().props.extensions).toEqual(EDITOR_EXTENSIONS);
  });
});
