// The Changes pane's tree (views/pane.ts, changeList.ts, menu.ts) against a stand-in shell and
// backend: selecting several files, which diff a click opens, the right-click menu of a file, of a
// selection, of a group or a folder and of the list itself, and the keys the tree hands to the view.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeBackend, ok } from "./fakeBackend.ts";
import { FakeShell, preload, type Node } from "./fakeShell.ts";

await preload(() => import("../views/pane.ts"));

let shell: FakeShell;
let backend: FakeBackend;

function repo(): FakeBackend {
  const b = new FakeBackend();
  b.changes = ok({
    conflicts: [{ path: "src/merge.rs", letter: "UU" }],
    staged: [{ path: "runner.toml", letter: "M", added: 1, removed: 1 }],
    unstaged: [{ path: "old.txt", letter: "D", added: 0, removed: 4 }, { path: "runner.toml", letter: "M", added: 3, removed: 1 }, { path: "src/a.rs", letter: "M" }, { path: "src/b.rs", letter: "M" }],
    untracked: [{ path: "notes/new.md", letter: "?" }],
  });
  return b;
}

const MERGE = "file:conflict:src/merge.rs";
const STAGED = "file:staged:runner.toml";
const SRC = "dir:unstaged:src";
const A = "file:unstaged:src/a.rs";
const B = "file:unstaged:src/b.rs";
const OLD = "file:unstaged:old.txt";
const RUNNER = "file:unstaged:runner.toml";
const NOTES = "dir:untracked:notes";
const NEW = "file:untracked:notes/new.md";
/** The rows, all open. */
const KEYS = ["group:conflict", "dir:conflict:src", MERGE, "group:staged", STAGED, "group:unstaged", SRC, A, B, OLD, RUNNER, "group:untracked", NOTES, NEW];

async function start(b = repo(), path: string[] = [], query: Record<string, string> = {}): Promise<void> {
  backend = b;
  shell = new FakeShell(b.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/pane.ts");
  shell.initPane(path, "compact", query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function send(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

const tree = (): Node => shell.one("ui-tree");
/** The files the tree shows selected, in the rows' order. */
const selected = (): string[] => KEYS.filter((k) => (tree().props.selected as string[]).includes(k));
const routes = (): unknown[] => shell.sent("navigate").map((m) => m.route);

/**
 * The person selects the row `key`, by a click unless `via` says otherwise. `shown` is the
 * selection the shell shows at once (its own guess, which it writes in the tree before the view
 * hears of it); the row alone when left out.
 */
async function select(key: string, more: { shown?: string[]; via?: string; ctrl?: boolean; shift?: boolean; anchor?: number } = {}): Promise<void> {
  const shown = more.shown ?? [key];
  tree().props.selected = shown;
  const mods = { ctrl: more.ctrl ?? false, shift: more.shift ?? false, alt: false };
  await send(tree(), "select", { key, index: KEYS.indexOf(key), via: more.via ?? "click", mods, selected: shown, ...(more.anchor === undefined ? {} : { anchor: more.anchor }) });
}

/** A right-click on the row `key`: the shell selects a row outside the selection first, then asks for the menu. */
async function rightClick(key: string): Promise<void> {
  if (!(tree().props.selected as string[]).includes(key)) await select(key, { via: "menu" });
  await send(tree(), "contextmenu", { key, index: KEYS.indexOf(key), x: 40, y: 60, via: "mouse" });
}

const item = (label: string): Node => shell.one("ui-menu-item", { label });
/** The menu's entries, each with whether it can be chosen. */
const entries = (): string[] => shell.all("ui-menu-item").map((n) => `${String(n.props.label)}${n.props.disabled === true ? " (off)" : ""}`);

afterEach(() => {
  shell.post({ t: "dispose" });
});

describe("selecting several files", () => {
  it("lets the tree select several rows and hands it Ctrl+A and Escape", async () => {
    await start();
    expect(tree().props).toMatchObject({ multiselect: true, keys: ["Mod+A", "Escape"], selected: [] });
  });

  it("opens the diff of the last file clicked, with Ctrl and Shift too, but not of one taken out", async () => {
    await start();
    await select(A);
    await select(OLD, { ctrl: true, shown: [A, OLD] });
    expect(routes()).toEqual(["papote:git/src/a.rs?side=unstaged", "papote:git/old.txt?side=unstaged"]);
    await select(OLD, { ctrl: true, shown: [A] });
    expect(routes()).toHaveLength(2);
    expect(selected()).toEqual([A]);
    await select(RUNNER, { shift: true, shown: [OLD, RUNNER], anchor: 9 });
    expect(routes().at(-1)).toBe("papote:git/runner.toml?side=unstaged");
    expect(routes()).toHaveLength(3);
  });

  it("takes the rows of a Shift range the shell did not hold, from the row last clicked", async () => {
    await start();
    await select(A);
    await select(RUNNER, { shift: true, shown: [A, RUNNER], anchor: 7 });
    expect(selected()).toEqual([A, B, OLD, RUNNER]);
    // Ctrl+Shift adds a range to it.
    await select(MERGE, { ctrl: true, shown: [A, B, OLD, RUNNER, MERGE] });
    await select(STAGED, { ctrl: true, shift: true, shown: [A, B, OLD, RUNNER, MERGE, STAGED], anchor: 2 });
    expect(selected()).toEqual([MERGE, STAGED, A, B, OLD, RUNNER]);
  });

  it("selects with the arrows and Shift+arrows without opening a diff", async () => {
    await start();
    await select(A, { via: "key" });
    await select(B, { via: "key", shift: true, shown: [A, B], anchor: 7 });
    expect(selected()).toEqual([A, B]);
    expect(routes()).toEqual([]);
  });

  it("selects every file under a folder on Ctrl+click, opening it, and takes them out on the next", async () => {
    await start();
    await select(SRC, { shown: [SRC] });
    expect(tree().props.count).toBe(12);
    expect(selected()).toEqual([]);
    await select(SRC, { ctrl: true, shown: [SRC] });
    expect(tree().props.count).toBe(14);
    expect(selected()).toEqual([A, B]);
    expect(tree().props.selected).not.toContain(SRC);
    await select(SRC, { ctrl: true, shown: [A, B, SRC] });
    expect(selected()).toEqual([]);
    // It stayed open: only a plain click opens and closes.
    expect(tree().props.count).toBe(14);
    expect(routes()).toEqual([]);
  });

  it("keeps the selection when a click opens or closes a folder, less the files that no longer show", async () => {
    await start();
    await select(OLD);
    await select(NEW, { ctrl: true, shown: [OLD, NEW] });
    await select(SRC, { shown: [SRC] });
    expect(selected()).toEqual([OLD, NEW]);
    await select(NOTES, { shown: [NOTES] });
    expect(selected()).toEqual([OLD]);
    // The chevron sends `toggle` alone: the same.
    await send(tree(), "toggle", { key: NOTES, index: 10, expanded: true });
    expect(selected()).toEqual([OLD]);
  });

  it("selects every file shown on Ctrl+A, and falls back to the focused row on Escape", async () => {
    await start();
    const mods = { ctrl: true, shift: false, alt: false, meta: false };
    await select(NOTES, { shown: [NOTES] });
    await send(tree(), "key", { name: "Mod+A", mods, key: A, index: 7 });
    expect(selected()).toEqual([MERGE, STAGED, A, B, OLD, RUNNER]);
    await send(tree(), "key", { name: "Escape", mods: { ...mods, ctrl: false }, key: B, index: 8 });
    expect(selected()).toEqual([B]);
    await send(tree(), "key", { name: "Escape", mods: { ...mods, ctrl: false }, key: SRC, index: 6 });
    expect(selected()).toEqual([]);
    expect(routes()).toEqual([]);
  });

  it("follows the file the work area moves to, unless the selection holds it", async () => {
    await start(repo(), ["runner.toml"], { side: "unstaged" });
    expect(selected()).toEqual([RUNNER]);
    await select(A, { ctrl: true, shown: [RUNNER, A] });
    shell.paneContext(["src", "a.rs"], { side: "unstaged" });
    await shell.settle();
    expect(selected()).toEqual([A, RUNNER]);
    // Taken out of the selection, the file shown is not selected again by the next read.
    await select(A, { ctrl: true, shown: [RUNNER] });
    await send(shell.one("ui-icon-button", { label: "Read the repository again" }));
    expect(selected()).toEqual([RUNNER]);
    shell.paneContext(["old.txt"], { side: "unstaged" });
    await shell.settle();
    expect(selected()).toEqual([OLD]);
  });

  it("drops a file that a new read no longer has", async () => {
    await start();
    await select(A);
    await select(B, { ctrl: true, shown: [A, B] });
    backend.changes = ok({ unstaged: [{ path: "src/a.rs", letter: "M" }] });
    await send(shell.one("ui-icon-button", { label: "Read the repository again" }));
    expect(tree().props.selected).toEqual([A]);
  });
});

describe("the menu of a file", () => {
  it("opens where the right-click was, with what applies to a file not staged", async () => {
    await start();
    await rightClick(A);
    expect(shell.one("ui-menu").props).toMatchObject({ open: true, at: { x: 40, y: 60 }, label: "Actions of a.rs" });
    expect(entries()).toEqual(["Open diff", "Open in editor", "Blame", "Stage", "Unstage (off)"]);
    expect(selected()).toEqual([A]);
    // The menu opens no diff by itself.
    expect(routes()).toEqual([]);
  });

  it("stages the file, closes, and reads the repository again", async () => {
    await start();
    const reads = backend.filters.length;
    await rightClick(A);
    await send(item("Stage"), "select");
    expect(backend.writes("stage")).toEqual([{ paths: ["src/a.rs"] }]);
    expect(shell.all("ui-menu")).toEqual([]);
    expect(backend.filters).toHaveLength(reads + 1);
  });

  it("unstages a staged file, and greys Stage", async () => {
    await start();
    await rightClick(STAGED);
    expect(entries()).toEqual(["Open diff", "Open in editor", "Blame", "Stage (off)", "Unstage"]);
    await send(item("Unstage"), "select");
    expect(backend.writes("unstage")).toEqual([{ paths: ["runner.toml"] }]);
  });

  it("greys the editor and the blame of a deleted file, and the blame of an untracked one", async () => {
    await start();
    await rightClick(OLD);
    expect(entries()).toEqual(["Open diff", "Open in editor (off)", "Blame (off)", "Stage", "Unstage (off)"]);
    await send(shell.one("ui-menu"), "close", { reason: "escape" });
    await rightClick(NEW);
    expect(entries()).toEqual(["Open diff", "Open in editor", "Blame (off)", "Stage", "Unstage (off)"]);
  });

  it("opens a conflicted file's resolver, and marks it resolved alone", async () => {
    await start();
    await rightClick(MERGE);
    expect(entries()).toEqual(["Resolve conflicts", "Open in editor", "Blame", "Stage", "Unstage (off)"]);
    await send(item("Resolve conflicts"), "select");
    expect(routes()).toEqual(["papote:git/src/merge.rs?side=conflict"]);
    await rightClick(MERGE);
    await send(item("Stage"), "select");
    expect(backend.writes("stage")).toEqual([{ paths: ["src/merge.rs"] }]);
  });

  it("opens the diff, the file in the editor and its blame", async () => {
    await start();
    await rightClick(A);
    expect(item("Open diff").props.keys).toBe("Enter");
    await send(item("Open diff"), "select");
    await rightClick(A);
    await send(item("Open in editor"), "select");
    await rightClick(A);
    await send(item("Blame"), "select");
    expect(routes()).toEqual(["papote:git/src/a.rs?side=unstaged", "papote:files/src/a.rs", "papote:git/src/a.rs?view=blame"]);
  });

  it("goes when it is closed, and choosing nothing does nothing", async () => {
    await start();
    await rightClick(A);
    await send(shell.one("ui-menu"), "close", { reason: "escape" });
    expect(shell.all("ui-menu")).toEqual([]);
    expect(backend.writes("stage")).toEqual([]);
    expect(routes()).toEqual([]);
  });
});

describe("the menu of a selection", () => {
  it("acts on all of it, with the entries of one file greyed and the counts said", async () => {
    await start();
    await select(A);
    await select(B, { ctrl: true, shown: [A, B] });
    await select(STAGED, { ctrl: true, shown: [A, B, STAGED] });
    await select(MERGE, { ctrl: true, shown: [A, B, STAGED, MERGE] });
    const opened = routes().length;
    await rightClick(B);
    expect(shell.one("ui-menu").props.label).toBe("Actions of 4 files");
    expect(entries()).toEqual(["Open diff (off)", "Open in editor (off)", "Blame (off)", "Stage 2 files", "Unstage 1 file"]);
    await send(item("Stage 2 files"), "select");
    // The conflicted file is left out: staging it would mark it resolved.
    expect(backend.writes("stage")).toEqual([{ paths: ["src/a.rs", "src/b.rs"] }]);
    expect(routes()).toHaveLength(opened);
  });

  it("is the row's alone for a right-click outside the selection, which that row becomes", async () => {
    await start();
    await select(A);
    await select(B, { ctrl: true, shown: [A, B] });
    await rightClick(OLD);
    expect(shell.one("ui-menu").props.label).toBe("Actions of old.txt");
    expect(selected()).toEqual([OLD]);
    await send(item("Stage"), "select");
    expect(backend.writes("stage")).toEqual([{ paths: ["old.txt"] }]);
  });

  it("is the selection's on the Menu key, and the focused row's when nothing is selected", async () => {
    await start();
    await select(A);
    await select(B, { ctrl: true, shown: [A, B] });
    await send(tree(), "contextmenu", { key: OLD, index: 9, x: 0, y: 84, via: "key" });
    expect(entries().slice(3)).toEqual(["Stage 2 files", "Unstage (off)"]);
    await send(shell.one("ui-menu"), "close", { reason: "escape" });
    await select(A, { ctrl: true, shown: [B] });
    await select(B, { ctrl: true, shown: [] });
    await send(tree(), "contextmenu", { key: OLD, index: 9, x: 0, y: 84, via: "key" });
    expect(shell.one("ui-menu").props.label).toBe("Actions of old.txt");
    // What the menu acts on is drawn selected.
    expect(tree().props.selected).toEqual([OLD]);
  });
});

describe("the menu of a group or a folder", () => {
  it("is of the files beneath a folder, which is marked while it is open", async () => {
    await start();
    await select(OLD);
    await rightClick(SRC);
    expect(shell.one("ui-menu").props.label).toBe("Actions of src");
    expect(entries()).toEqual(["Open diff (off)", "Open in editor (off)", "Blame (off)", "Stage 2 files", "Unstage (off)"]);
    expect(tree().props.selected).toEqual([SRC]);
    await send(item("Stage 2 files"), "select");
    expect(backend.writes("stage")).toEqual([{ paths: ["src/a.rs", "src/b.rs"] }]);
    expect(tree().props.selected).toEqual([]);
  });

  it("is of a group's files, or of everything when the group is all there is to act on", async () => {
    await start();
    await rightClick("group:staged");
    expect(entries().slice(3)).toEqual(["Stage (off)", "Unstage 1 file"]);
    await send(item("Unstage 1 file"), "select");
    expect(backend.writes("unstage")).toEqual([{ paths: ["runner.toml"] }]);
    backend.changes = ok({ staged: [{ path: "a.txt", letter: "M" }], unstaged: [{ path: "b.txt", letter: "M" }] });
    await send(shell.one("ui-icon-button", { label: "Read the repository again" }));
    await rightClick("group:unstaged");
    await send(item("Stage 1 file"), "select");
    expect(backend.writes("stage")).toEqual([{ all: true }]);
  });

  it("never stages a conflict through its folder or its group", async () => {
    await start();
    await rightClick("dir:conflict:src");
    expect(entries().slice(3)).toEqual(["Stage (off)", "Unstage (off)"]);
    await send(shell.one("ui-menu"), "close", { reason: "outside" });
    await rightClick("group:conflict");
    expect(entries().slice(3)).toEqual(["Stage (off)", "Unstage (off)"]);
  });
});

describe("the list's own menu", () => {
  const offRows = (): Promise<void> => send(tree(), "contextmenu", { x: 10, y: 300, via: "mouse" });

  it("opens off the rows: Select all, Stage all changes, Unstage all, Refresh", async () => {
    await start();
    await offRows();
    expect(shell.one("ui-menu").props).toMatchObject({ at: { x: 10, y: 300 }, label: "Changed files" });
    expect(entries()).toEqual(["Select all", "Stage all changes", "Unstage all", "Refresh"]);
    await send(item("Select all"), "select");
    expect(selected()).toEqual([MERGE, STAGED, A, B, OLD, RUNNER, NEW]);
    await offRows();
    await send(item("Stage all changes"), "select");
    // With a conflict, by path: `all` would mark it resolved.
    expect(backend.writes("stage")).toEqual([{ paths: ["old.txt", "runner.toml", "src/a.rs", "src/b.rs", "notes/new.md"] }]);
    await offRows();
    await send(item("Unstage all"), "select");
    expect(backend.writes("unstage")).toEqual([{ paths: ["runner.toml"] }]);
    const reads = backend.filters.length;
    await offRows();
    await send(item("Refresh"), "select");
    expect(backend.filters).toHaveLength(reads + 1);
  });

  it("greys what has nothing to act on", async () => {
    const b = new FakeBackend();
    b.changes = ok({ staged: [{ path: "a.txt", letter: "M" }] });
    await start(b);
    await offRows();
    expect(entries()).toEqual(["Select all", "Stage all changes (off)", "Unstage all", "Refresh"]);
    await send(item("Unstage all"), "select");
    expect(b.writes("unstage")).toEqual([{ all: true }]);
  });
});
