// An open file deleted or moved on disk (views/diskSync.ts, filePane.ts, paneSave.ts), run in the
// tab view against a stand-in shell (fakeShell.ts): the editor keeps the text and its Unsaved
// mark, a strip says the file is gone, Save again writes it back (`editor.recreate`) before the
// editor's save, Discard drops the edits, closing asks; and a Files tab opened again on a file
// gone (the shell's store holding its edits) shows its editor, not "Could not open".

import { afterEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");
let shell: FakeShell;
/** Whether a.txt is on disk. */
let onDisk = true;
let recreate: () => unknown = () => ({ version: "v1" });

async function start(file = "a.txt", query: Record<string, string> = {}): Promise<void> {
  shell = new FakeShell({
    "tree.list": () => ({ path: "", entries: onDisk ? [{ name: file, dir: false, size: 10 }] : [] }),
    "file.info": ({ path }) => {
      if (!onDisk) throw new Error(`file not found: ${String(path)}`);
      return { path, size: 10, binary: false, tooLarge: false, maxOpenMB: 8 };
    },
    // Rendered reads the file as saved.
    "editor.open": ({ path }) => {
      if (!onDisk) throw new Error(`file not found: ${String(path)}`);
      return { version: "v1", size: 4, lines: 2, eol: "\n", encoding: "utf-8", mode: "buffer", text: "# A\n" };
    },
    "editor.version": () => (onDisk ? { version: "v1" } : { gone: true }),
    "editor.recreate": () => recreate(),
    "editor.dirty": () => ({}),
    "editor.proposals": () => ({ proposals: [] }),
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
  shell.post({ t: "context", context: { tab: "files", path: [file], query } });
  await shell.settle();
}

const editor = () => shell.find("ui-code-editor");

async function on(node: ReturnType<FakeShell["find"]>, name: string, payload: unknown): Promise<void> {
  shell.event(node, name, payload);
  await shell.settle();
}

async function press(label: string): Promise<void> {
  await on(shell.find("ui-button", (n) => shell.text(n) === label), "press", {});
}

const hasText = (text: string) => shell.all("ui-text").some((n) => shell.text(n) === text);
const ready = () => on(editor(), "ready", { version: "v1", mode: "buffer", lines: 3, eol: "\n", encoding: "utf-8" });

function commands(name: string): unknown[] {
  return shell.messages.filter((m) => (m as { t?: string }).t === "command" && (m as { name?: string }).name === name);
}

function calls(handler: string): unknown[] {
  return shell.messages
    .filter((m): m is { t: string; handler: string; args: unknown } => (m as { t?: string }).t === "call" && (m as { handler?: string }).handler === handler)
    .map((m) => m.args);
}

const toasts = () => shell.messages.filter((m) => (m as { t?: string }).t === "toast") as { text: string }[];

/** The disk look finds `file` gone, or back (the backend's `disk` notice makes it look now). */
async function deleteOnDisk(file = "a.txt", there = false): Promise<void> {
  onDisk = there;
  shell.post({ t: "view-event", name: "disk", data: { path: file } });
  await shell.settle();
}

async function pick(mode: "text" | "rendered"): Promise<void> {
  await on(shell.find("ui-segmented"), "change", { value: mode });
}

const unsavedMark = () => shell.all("ui-page-header").some((n) => JSON.stringify(n.props).includes(s.t("unsaved")));

afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
  onDisk = true;
  recreate = () => ({ version: "v1" });
});

describe("a file with unsaved edits deleted on disk", () => {
  it("keeps its editor and Unsaved mark, and a strip says it was deleted", async () => {
    await start();
    await ready();
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await deleteOnDisk();
    expect(hasText(s.t("deletedNote", { name: "a.txt" }))).toBe(true);
    expect(toasts().at(-1)?.text).toBe(s.t("deletedToast", { name: "a.txt" }));
    expect(shell.all("ui-code-editor")).toHaveLength(1);
    expect(unsavedMark()).toBe(true);
    // Back on disk: the strip goes.
    onDisk = true;
    shell.post({ t: "view-event", name: "disk", data: { path: "a.txt" } });
    await shell.settle();
    expect(hasText(s.t("deletedNote", { name: "a.txt" }))).toBe(false);
  });

  it("Save again writes the file back as the editor's base, then the editor saves", async () => {
    await start();
    await ready();
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await deleteOnDisk();
    await press(s.t("saveAgain"));
    expect(calls("editor.recreate")).toEqual([{ path: "a.txt", base: "v1" }]);
    expect(commands("save.run")).toHaveLength(1);
    expect(hasText(s.t("deletedNote", { name: "a.txt" }))).toBe(false);
  });

  it("a write-back refused says why and sends no save", async () => {
    await start();
    await ready();
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await deleteOnDisk();
    recreate = () => {
      throw new Error("no longer kept");
    };
    await press(s.t("saveAgain"));
    expect(commands("save.run")).toEqual([]);
    expect(toasts().at(-1)?.text).toContain(s.t("saveFailed", { name: "a.txt", reason: "" }).trim());
    expect(hasText(s.t("deletedNote", { name: "a.txt" }))).toBe(true);
  });

  it("a save refused `gone` before the look noticed gives the strip", async () => {
    await start();
    await ready();
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await press(s.t("save"));
    await on(editor(), "error", { code: "gone", message: "a.txt was deleted or moved since it was opened; your text is kept, not saved" });
    expect(hasText(s.t("deletedNote", { name: "a.txt" }))).toBe(true);
  });

  it("closing its tab asks, and Discard and close drops the edits without asking", async () => {
    await start();
    await ready();
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await deleteOnDisk();
    shell.post({ t: "view-event", name: "action", data: { action: "tab-close", path: "a.txt" } });
    await shell.settle();
    const dialog = () => shell.all("ui-dialog").find((d) => d.props.title === s.t("closeTitle", { name: "a.txt" }));
    expect(dialog()?.props.open).toBe(true);
    await press(s.t("cancel"));
    await press(s.t("discardClose"));
    expect(commands("doc.close")).toHaveLength(1);
    expect(shell.all("ui-code-editor")).toEqual([]);
    expect(dialog()?.props.open).toBe(false);
  });
});

describe("a Markdown file with unsaved edits deleted on disk", () => {
  const note = () => hasText(s.t("deletedNote", { name: "a.md" }));
  const noSaveFailed = () => toasts().every((t) => (t as { tone?: string }).tone !== "danger");

  it("keeps its strip through Text, Rendered and Text again, and Save writes it back", async () => {
    await start("a.md", { view: "text" });
    await ready();
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await deleteOnDisk("a.md");
    expect(note()).toBe(true);
    // Rendered has no saved file to draw: it says so and keeps the switch.
    await pick("rendered");
    expect(shell.all("ui-empty").some((n) => n.props.title === s.t("goneDoc"))).toBe(true);
    expect(shell.all("ui-segmented")).toHaveLength(1);
    await pick("text");
    await ready();
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    expect(note()).toBe(true);
    await press(s.t("save"));
    expect(calls("editor.recreate")).toEqual([{ path: "a.md", base: "v1" }]);
    expect(commands("save.run")).toHaveLength(1);
    expect(noSaveFailed()).toBe(true);
  });

  it("deleted while Rendered shows: Text then gives the strip, and Save writes it back", async () => {
    await start("a.md", { view: "text" });
    await ready();
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await pick("rendered");
    await deleteOnDisk("a.md");
    expect(toasts().at(-1)?.text).toBe(s.t("deletedToast", { name: "a.md" }));
    await pick("text");
    await ready();
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    expect(note()).toBe(true);
    await press(s.t("save"));
    expect(calls("editor.recreate")).toEqual([{ path: "a.md", base: "v1" }]);
    expect(noSaveFailed()).toBe(true);
  });
});

describe("a file in a clash with the disk, deleted then back", () => {
  it("shows the clash strip again, so auto save stays held until it is settled", async () => {
    await start();
    await ready();
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await on(editor(), "conflict", { theirs: "v2" });
    const clash = () => hasText(s.t("clashNote", { name: "a.txt" }));
    expect(clash()).toBe(true);
    await deleteOnDisk();
    expect([clash(), hasText(s.t("deletedNote", { name: "a.txt" }))]).toEqual([false, true]);
    await deleteOnDisk("a.txt", true);
    expect([clash(), hasText(s.t("deletedNote", { name: "a.txt" }))]).toEqual([true, false]);
  });
});

describe("a Files tab opened again on a file gone from disk", () => {
  it("shows the kept edits in the editor, with the deleted strip", async () => {
    onDisk = false;
    await start();
    expect(hasText(s.t("openFailed", { path: "a.txt", reason: "Error: file not found: a.txt" }))).toBe(false);
    expect(shell.all("ui-code-editor")).toHaveLength(1);
    // The shell's store held the buffer: `ready`, then its mark; the look finds the file gone.
    await ready();
    await on(editor(), "dirty", { dirty: true, rev: 4 });
    expect(unsavedMark()).toBe(true);
    expect(hasText(s.t("deletedNote", { name: "a.txt" }))).toBe(true);
  });

  it("says plainly it is no longer on disk when no edits were kept", async () => {
    onDisk = false;
    await start();
    await on(editor(), "error", { code: "error", message: "file not found: a.txt" });
    expect(shell.all("ui-code-editor")).toEqual([]);
    expect(hasText(s.t("openGone", { path: "a.txt" }))).toBe(true);
  });
});
