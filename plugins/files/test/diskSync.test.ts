// The open file against the disk and the agent (views/diskSync.ts), run in the tab view against a
// stand-in shell (fakeShell.ts): the editor's `merged`, `conflict`, `resolved` and `proposal`
// events become strips, toasts, commands and backend calls; Compare places a `ui-diff`.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");
let shell: FakeShell;
let proposals: unknown[] = [];

async function start(): Promise<void> {
  proposals = [];
  shell = new FakeShell({
    "tree.list": () => ({ path: "", entries: [{ name: "a.txt", dir: false, size: 10 }] }),
    "file.info": ({ path }) => ({ path, size: 10, binary: false, tooLarge: false, maxOpenMB: 8 }),
    "editor.version": () => ({ version: "v1" }),
    "editor.dirty": () => ({}),
    "editor.proposals": () => ({ proposals }),
    "editor.proposal": () => ({ known: true }),
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
  shell.post({ t: "context", context: { tab: "files", path: ["a.txt"], query: {} } });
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

/** The commands the view sent, by name, with their arguments. */
function commands(name: string): unknown[] {
  return shell.messages
    .filter((m): m is { t: string; name: string; args?: unknown } => (m as { t?: string }).t === "command" && (m as { name?: string }).name === name)
    .map((m) => m.args ?? null);
}

/** The backend calls the view made to `handler`, with their arguments. */
function calls(handler: string): unknown[] {
  return shell.messages
    .filter((m): m is { t: string; handler: string; args: unknown } => (m as { t?: string }).t === "call" && (m as { handler?: string }).handler === handler)
    .map((m) => m.args);
}

function toasts(): { text: string; action?: { label: string } }[] {
  return shell.messages.filter((m) => (m as { t?: string }).t === "toast") as { text: string; action?: { label: string } }[];
}

const clean = () => {
  expect(shell.messages.filter((m) => (m as { t?: string }).t === "error")).toEqual([]);
  expect(shell.refused).toEqual([]);
};

beforeEach(async () => {
  await start();
  await on(editor(), "ready", { version: "v1", mode: "buffer", lines: 3, eol: "\n", encoding: "utf-8" });
});

// The view is closed as the shell closes it. Left running, its disk watch would look again on a real
// timer (POLL_MS) during a later test: its `editor.version` call goes to that test's shell, whose
// answer can settle the new view's call of the same id (an `editor.proposals`, say) with the wrong value.
afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
});

describe("a change on disk", () => {
  it("merged: a strip with Undo the merge and Compare, and a toast with Compare", async () => {
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await on(editor(), "merged", { version: "v2", changes: 2, lines: [3, 41], rev: 2 });
    expect(hasText(s.plural("mergedNote", 2, { lines: s.plural("lines", 2, { list: s.list(["3", "41"]) }) }))).toBe(true);
    const toast = toasts().at(-1);
    expect(toast?.text).toBe(s.plural("mergedToast", 2, { name: "a.txt" }));
    expect(toast?.action?.label).toBe(s.t("compare"));
    await press(s.t("undoMerge"));
    expect(commands("merge.undo")).toHaveLength(1);
    expect(hasText(s.t("unmergedNote"))).toBe(true);
    // The merged toast is replaced (same id), as the trash's Undo replaces its toast.
    const after = toasts().at(-1) as { text: string; id?: string; timeoutMs?: number; action?: unknown } | undefined;
    expect(after?.text).toBe(s.t("unmergedToast", { name: "a.txt" }));
    expect(after?.id).toBe((toast as { id?: string }).id);
    expect(after?.action).toBeUndefined();
    expect(after?.timeoutMs).toBe(3000);
    clean();
  });

  it("Undo the merge changes the strip in place: the button pressed stays, so it keeps the keyboard focus", async () => {
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await on(editor(), "merged", { version: "v2", changes: 1, lines: [3], rev: 2 });
    const strip = shell.find("ui-callout", (n) => shell.text(n).includes(s.t("undoMerge")));
    const undo = shell.find("ui-button", (n) => shell.text(n) === s.t("undoMerge")).id;
    await press(s.t("undoMerge"));
    expect(shell.find("ui-callout", (n) => n.id === strip.id).props.dismissible).toBe(false);
    // The same node, now the strip's dismiss, still in the tree.
    const same = shell.find("ui-button", (n) => n.id === undo);
    expect(shell.text(same)).toBe(s.t("dismiss"));
    expect(shell.all("ui-button").some((n) => shell.text(n) === s.t("compare"))).toBe(false);
    expect(hasText(s.t("unmergedNote"))).toBe(true);
    expect(commands("merge.undo")).toHaveLength(1);
    // Pressing it dismisses the strip, as the other notes do.
    await on(same, "press", {});
    expect(hasText(s.t("unmergedNote"))).toBe(false);
    expect(commands("merge.undo")).toHaveLength(1);
    clean();
  });

  it("the merged strip goes once the buffer is clean again", async () => {
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await on(editor(), "merged", { version: "v2", changes: 1, lines: [3], rev: 2 });
    expect(hasText(s.plural("mergedNote", 1, { lines: s.plural("lines", 1, { list: s.list(["3"]) }) }))).toBe(true);
    await on(editor(), "dirty", { dirty: false, rev: 3 });
    expect(shell.all("ui-button").some((n) => shell.text(n) === s.t("undoMerge"))).toBe(false);
    clean();
  });

  it("conflict: Keep mine and Take theirs are the editor's commands, resolved gives the note", async () => {
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await on(editor(), "conflict", { theirs: "v2" });
    expect(hasText(s.t("clashNote", { name: "a.txt" }))).toBe(true);
    await press(s.t("takeTheirs"));
    expect(commands("conflict.takeTheirs")).toHaveLength(1);
    await press(s.t("keepMine"));
    expect(commands("conflict.keepMine")).toHaveLength(1);
    await on(editor(), "resolved", { choice: "theirs", version: "v2", rev: 3 });
    expect(hasText(s.t("tookNote"))).toBe(true);
    expect(hasText(s.t("clashNote", { name: "a.txt" }))).toBe(false);
    clean();
  });

  it("with onDiskChange ask, the strip and the toast say the file changed, not that lines clash", async () => {
    shell.post({ t: "view-event", name: "options", data: { liveDebounceMs: 300, liveMaxKB: 1024, autoSave: "off", autoSaveDelayMs: 1000, onDiskChange: "ask" } });
    await shell.settle();
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await on(editor(), "conflict", { theirs: "v2" });
    expect(hasText(s.t("askNote", { name: "a.txt" }))).toBe(true);
    expect(hasText(s.t("clashNote", { name: "a.txt" }))).toBe(false);
    expect(toasts().at(-1)?.text).toBe(s.t("askToast", { name: "a.txt" }));
    // The same buttons settle it.
    await press(s.t("keepMine"));
    expect(commands("conflict.keepMine")).toHaveLength(1);
    clean();
  });

  it("Compare places the disk against the buffer in resolve mode, closed when no change is left", async () => {
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await on(editor(), "conflict", { theirs: "v2" });
    await press(s.t("compare"));
    const diff = shell.find("ui-diff");
    expect(diff.props).toMatchObject({
      path: "a.txt",
      mode: "resolve",
      // It takes the height its column gives it, beside the editor (its own box spilled under it).
      fill: true,
      a: { label: s.t("onDisk"), source: "editor", args: { path: "a.txt" } },
      b: { label: s.t("yours"), doc: "a.txt" },
    });
    // The editor stays: it reports dirty and saved while the diff edits the document.
    expect(shell.all("ui-code-editor")).toHaveLength(1);
    await on(diff, "hunks", { count: 1 });
    expect(shell.all("ui-diff")).toHaveLength(1);
    await on(diff, "hunks", { count: 0 });
    expect(shell.all("ui-diff")).toEqual([]);
    clean();
  });

  it("Close closes the compare, and showing another file drops strip and compare", async () => {
    await on(editor(), "conflict", { theirs: "v2" });
    await press(s.t("compare"));
    await press(s.t("closeCompare"));
    expect(shell.all("ui-diff")).toEqual([]);
    await press(s.t("compare"));
    shell.post({ t: "context", context: { tab: "files", path: [], query: {} } });
    await shell.settle();
    expect(shell.all("ui-diff")).toEqual([]);
    expect(hasText(s.t("clashNote", { name: "a.txt" }))).toBe(false);
    clean();
  });

  it("each dirty flip is told to the backend", async () => {
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await on(editor(), "dirty", { dirty: false, rev: 2 });
    expect(calls("editor.dirty")).toEqual([
      { path: "a.txt", dirty: true },
      { path: "a.txt", dirty: false },
    ]);
  });
});

describe("an agent's edit held for the person", () => {
  const p1 = { id: "p1", base: "v1", changes: [{ from: 0, to: 3, insert: "ONE" }] };

  it("is shown when the backend says so, and its outcome goes back", async () => {
    proposals = [p1];
    shell.post({ t: "view-event", name: "proposal", data: { path: "a.txt" } });
    await shell.settle();
    expect(commands("proposal.show")).toEqual([{ ...p1, label: s.t("proposalLabel") }]);
    await on(editor(), "proposal", { id: "p1", outcome: "accepted" });
    expect(calls("editor.proposal")).toEqual([{ id: "p1", outcome: "accepted" }]);
    clean();
  });

  it("is asked for when the editor is ready, and a stale one offers a read-only compare", async () => {
    proposals = [p1];
    await on(editor(), "ready", { version: "v1", mode: "buffer", lines: 3, eol: "\n", encoding: "utf-8" });
    expect(commands("proposal.show")).toHaveLength(1);
    await on(editor(), "proposal", { id: "p1", outcome: "stale" });
    expect(hasText(s.t("staleNote", { name: "a.txt" }))).toBe(true);
    await press(s.t("compare"));
    expect(shell.find("ui-diff").props).toMatchObject({ mode: "view", fill: true, a: { source: "proposal", args: { id: "p1" } }, b: { doc: "a.txt" } });
    clean();
  });

  it("is not shown for a notice about another file", async () => {
    proposals = [p1];
    shell.post({ t: "view-event", name: "proposal", data: { path: "b.txt" } });
    await shell.settle();
    expect(commands("proposal.show")).toEqual([]);
  });
});
