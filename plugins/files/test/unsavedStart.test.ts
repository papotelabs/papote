// The files the shell holds with unsaved edits when the Files tab starts (`unsavedDocuments()`,
// kept over a restart too): marked from the first frame, before any editor opens them. Their tab
// comes back in the background and shows the dot, Close asks, a rename is refused; a document of
// another root marks nothing here. Each view is disposed at the end.

import { afterEach, describe, expect, it, vi } from "vitest";
import { PaneMarks } from "../views/paneMarks.ts";
import { docPlace } from "../views/root.ts";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");
let shell: FakeShell;

const ROOTS: Record<string, string[]> = { "": ["a.md", "b.txt"], "fix-x": ["wt.txt"] };

async function settled(): Promise<void> {
  for (let i = 0; i < 4; i++) await shell.settle();
}

/** A new view, at the root `worktree`, whose shell holds unsaved edits of `docs`. */
async function start(docs: { doc: string; loaded: boolean }[], worktree: string | null = null): Promise<void> {
  shell = new FakeShell({
    "tree.list": ({ path, folder }) => {
      if (path !== "") throw new Error("no such folder");
      const names = ROOTS[typeof folder === "string" ? folder : ""] ?? [];
      return { path, entries: names.map((name) => ({ name, dir: false, size: 1 })) };
    },
    "file.info": ({ path, folder }) => {
      if (!(ROOTS[typeof folder === "string" ? folder : ""] ?? []).includes(String(path))) throw new Error(`file not found: ${String(path)}`);
      return { path, size: 1, binary: false, tooLarge: false, maxOpenMB: 8 };
    },
    "file.trash": ({ path }) => {
      throw new Error(`file not found: ${String(path)}`);
    },
  });
  shell.unsavedDocs = docs;
  shell.install();
  vi.spyOn(console, "warn").mockImplementation(() => {});
  vi.resetModules();
  await import("../views/tab.ts");
  shell.post({ t: "init", api: 1, slot: "shell.tab", context: { tab: "files", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular", worktree });
  await settled();
}

afterEach(async () => {
  try {
    expect(shell.refused).toEqual([]);
  } finally {
    shell.post({ t: "dispose" });
    await settled();
  }
});

const strip = () => shell.all("ui-tabs").find((n) => n.props.label === s.t("tabsLabel"));
const tabs = () => (strip()?.children ?? []).map((id) => shell.nodes.get(id)?.props ?? {});
const tab = (key: string) => tabs().find((t) => t.key === key);
const closeDialog = (name: string) => shell.find("ui-dialog", (n) => n.props.title === s.t("closeTitle", { name }));
const button = (name: string, label: string) => {
  const found = [...shell.walk(closeDialog(name).id)].find((n) => n.tag === "ui-button" && shell.text(n) === label);
  if (!found) throw new Error(`no button ${label}`);
  return found;
};
/** The Explorer's header says `text` (its note). */
const says = (text: string) => shell.all("ui-page-header").some((n) => n.props.meta === text);

async function on(node: Parameters<FakeShell["event"]>[0], name: string, payload: unknown = {}): Promise<void> {
  shell.event(node, name, payload);
  await settled();
}

async function action(name: string, path: string): Promise<void> {
  shell.post({ t: "view-event", name: "action", data: { action: name, path, dir: false } });
  await settled();
}

describe("unsaved edits the shell held when the view started", () => {
  it.each([true, false])("mark their file before any editor opens it (loaded: %s): a tab with the dot, Close asks, a rename is refused", async (loaded) => {
    await start([{ doc: "b.txt", loaded }]);
    expect(shell.all("ui-code-editor")).toEqual([]);
    expect(tab("b.txt")).toMatchObject({ dot: true });
    expect(tabs().find((t) => t.current === true)).toBeUndefined();

    await action("rename", "b.txt");
    expect(says(s.t("unsavedRename", { name: "b.txt" }))).toBe(true);

    await on(strip()!, "close", { key: "b.txt" });
    expect(closeDialog("b.txt").props.open).toBe(true);
    await on(button("b.txt", s.t("cancel")), "press");
    expect(tab("b.txt")).toMatchObject({ dot: true });
    expect(shell.unsavedForgotten).toEqual([]);
  });

  it("Don't save on a file still there drops the edits through its editor, not through the shell's list", async () => {
    await start([{ doc: "b.txt", loaded: true }]);
    await on(strip()!, "close", { key: "b.txt" });
    const editor = shell.find("ui-code-editor");
    await on(button("b.txt", s.t("closeDiscard")), "press");
    expect(shell.messages.some((m) => (m as { t?: string; name?: string; node?: string }).name === "doc.close" && (m as { node?: string }).node === editor.id)).toBe(true);
    expect(shell.unsavedForgotten).toEqual([]);
    expect(tab("b.txt")).toBeUndefined();
  });

  it("a later dirty: false clears the mark, as for a file opened in this view", async () => {
    await start([{ doc: "b.txt", loaded: false }]);
    await on(strip()!, "select", { key: "b.txt" });
    shell.post({ t: "context", context: { tab: "files", path: ["b.txt"], query: {} } });
    await settled();
    await on(shell.find("ui-code-editor"), "dirty", { dirty: false, rev: 2 });
    expect(tab("b.txt")).toMatchObject({ dot: false });
  });

  // A file gone from disk opens in its editor, which loads the kept text (diskSync.ts's `openGone`).
  // When it cannot, no editor holds the edits: Don't save drops the shell's kept copy itself.
  const editorFails = () => on(shell.find("ui-code-editor"), "error", { code: "not-found", message: "file not found" });

  it("a file gone since, whose editor cannot load the kept text: Don't save drops the mark and the shell's kept copy", async () => {
    await start([{ doc: "gone.txt", loaded: false }]);
    expect(tab("gone.txt")).toMatchObject({ dot: true });
    await on(strip()!, "close", { key: "gone.txt" });
    await editorFails();
    expect(shell.all("ui-code-editor")).toEqual([]);
    await on(button("gone.txt", s.t("closeDiscard")), "press");
    expect(tab("gone.txt")).toBeUndefined();
    expect(shell.unsavedForgotten).toEqual(["gone.txt"]);
    await action("rename", "gone.txt");
    expect(says(s.t("unsavedRename", { name: "gone.txt" }))).toBe(false);
    // The next start: the shell no longer lists it, and no tab or dot comes back.
    const left = shell.unsavedDocs;
    shell.post({ t: "dispose" });
    await settled();
    await start(left);
    expect(tab("gone.txt")).toBeUndefined();
  });

  it("a file gone since, whose editor loaded the kept text: Don't save drops it through the editor", async () => {
    await start([{ doc: "gone.txt", loaded: false }]);
    await on(strip()!, "close", { key: "gone.txt" });
    const editor = shell.find("ui-code-editor");
    await on(button("gone.txt", s.t("closeDiscard")), "press");
    expect(shell.messages.some((m) => (m as { name?: string; node?: string }).name === "doc.close" && (m as { node?: string }).node === editor.id)).toBe(true);
    expect(shell.unsavedForgotten).toEqual([]);
    expect(tab("gone.txt")).toBeUndefined();
  });

  it("deleting a gone unsaved file from the tree, with Don't save, drops the worktree's kept copy", async () => {
    await start([{ doc: "wt:fix-x:gone.txt", loaded: false }], "fix-x");
    await action("delete", "gone.txt");
    await editorFails();
    await on(button("gone.txt", s.t("closeDiscard")), "press");
    expect(shell.unsavedForgotten).toEqual(["wt:fix-x:gone.txt"]);
    expect(tab("gone.txt")).toBeUndefined();
  });

  it("a worktree's document marks nothing in the main checkout, and its own root when shown", async () => {
    await start([{ doc: "wt:fix-x:b.txt", loaded: true }]);
    expect(tab("b.txt")).toBeUndefined();
    shell.post({ t: "dispose" });
    await settled();
    await start([{ doc: "wt:fix-x:wt.txt", loaded: true }, { doc: "b.txt", loaded: true }], "fix-x");
    expect(tab("wt.txt")).toMatchObject({ dot: true });
    expect(tab("b.txt")).toBeUndefined();
  });
});

describe("unsaved text the shell kept alone, over a reload", () => {
  it("is cold in its own root until its editor speaks of it", () => {
    const marks = new PaneMarks();
    marks.seedDirty("", [{ root: "", path: "a.md", cold: true }, { root: "", path: "b.txt" }, { root: "fix-x", path: "wt.txt", cold: true }]);
    expect([marks.cold("a.md"), marks.cold("b.txt"), marks.cold("wt.txt")]).toEqual([true, false, false]);
    expect(marks.setDirty("a.md", true)).toBe(false);
    expect([marks.cold("a.md"), marks.dirty.has("a.md")]).toEqual([false, true]);
    marks.showRoot("", "fix-x");
    expect([marks.cold("wt.txt"), marks.dirty.has("wt.txt"), marks.cold("a.md")]).toEqual([true, true, false]);
  });
});

describe("docPlace", () => {
  it("reads the root and path of an editor document id", () => {
    expect(docPlace("src/a.ts")).toEqual({ root: "", path: "src/a.ts" });
    expect(docPlace("wt:fix-x:src/a.ts")).toEqual({ root: "fix-x", path: "src/a.ts" });
    expect(docPlace("")).toBeNull();
    expect(docPlace("wt::a.ts")).toBeNull();
    expect(docPlace("wt:fix-x:")).toBeNull();
    expect(docPlace("wt:fix-x")).toBeNull();
  });
});
