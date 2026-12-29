// The editor tabs of the Files tab (views/openFiles.ts, editorTabs.ts), run in the tab view against
// a stand-in shell (fakeShell.ts): a tab per file opened, picking and closing tabs, the dialog
// before unsaved edits are lost, the tab menu's items, Ctrl W and Ctrl Tab, a rename. Every test
// ends with no refused record and no view error: the view never names a removed node.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");

const listings: Record<string, unknown> = {
  "": { path: "", entries: [{ name: "src", dir: true }, { name: "a.txt", dir: false, size: 1 }, { name: "b.txt", dir: false, size: 1 }, { name: "c.txt", dir: false, size: 1 }] },
  src: { path: "src", entries: [{ name: "a.txt", dir: false, size: 1 }] },
  lib: { path: "lib", entries: [{ name: "a.txt", dir: false, size: 1 }] },
};

let shell: FakeShell;

/** Closes the view as the shell closes it: left running, its disk watch polls on a real timer during a later test. */
async function close(): Promise<void> {
  shell.post({ t: "dispose" });
  await shell.settle();
}

async function start(): Promise<void> {
  if (shell) await close();
  shell = new FakeShell({
    "tree.list": ({ path }) => listings[String(path)] ?? Promise.reject(new Error("no such folder")),
    "file.info": ({ path }) => (path === "src" ? { path, dir: true } : { path, size: 1, binary: false, tooLarge: false, maxOpenMB: 8 }),
    "file.rename": ({ from, to }) => ({ from, to, dir: from === "src" }),
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
}

/** The address names `path` (a link, Back, a tree click once followed). */
async function open(path: string): Promise<void> {
  shell.post({ t: "context", context: { tab: "files", path: path === "" ? [] : path.split("/"), query: {} } });
  await shell.settle();
}

const strip = () => shell.find("ui-tabs", (n) => n.props.label === s.t("tabsLabel"));
const hasStrip = () => shell.all("ui-tabs").some((n) => n.props.label === s.t("tabsLabel"));
const tabs = () => strip().children.map((id) => shell.nodes.get(id)?.props ?? {});
const keys = () => tabs().map((t) => t.key);
const current = () => tabs().find((t) => t.current === true)?.key;
const tab = (key: string) => tabs().find((t) => t.key === key) ?? {};
const editor = () => shell.find("ui-code-editor");
const dialog = () => shell.find("ui-dialog", (n) => n.props.title === s.t("closeTitle", { name: "a.txt" }));
/** A button of the Save-changes dialog. */
const button = (label: string) => {
  const found = [...shell.walk(dialog().id)].find((n) => n.tag === "ui-button" && shell.text(n) === label);
  if (!found) throw new Error(`no button ${label} in the dialog`);
  return found;
};

async function on(node: ReturnType<typeof editor>, name: string, payload: unknown): Promise<void> {
  shell.event(node, name, payload);
  await shell.settle();
}
const press = (label: string) => on(button(label), "press", {});

function sent<T>(t: string): T[] {
  return shell.messages.filter((m) => (m as { t?: string }).t === t) as T[];
}
const commands = (name: string) => sent<{ name: string; node: string }>("command").filter((m) => m.name === name).map((m) => m.node);
const navigations = () => sent<{ path?: string[]; replace?: boolean }>("navigate").map(({ path, replace }) => ({ path, replace }));

async function menu(action: string, path: string): Promise<void> {
  shell.post({ t: "view-event", name: "action", data: { action, path, dir: false } });
  await shell.settle();
}

beforeEach(start);
afterEach(async () => {
  try {
    expect(shell.refused).toEqual([]);
    expect(sent("error")).toEqual([]);
  } finally {
    await close();
  }
});

describe("a tab per open file", () => {
  it("starts without a strip, and opens each file in a tab of its own after the current one", async () => {
    expect(hasStrip()).toBe(false);
    await open("a.txt");
    await open("b.txt");
    expect(keys()).toEqual(["a.txt", "b.txt"]);
    expect(current()).toBe("b.txt");
    await open("a.txt");
    expect(keys()).toEqual(["a.txt", "b.txt"]);
    expect(current()).toBe("a.txt");
    await open("c.txt");
    expect(keys()).toEqual(["a.txt", "c.txt", "b.txt"]);
    expect(tab("c.txt")).toMatchObject({ label: "c.txt", icon: "file-text", closable: true, dot: false, lock: false, menu: "files.editor-tab" });
    expect(strip().props.reorderable).toBe(true);
  });

  it("picking a tab navigates to its file, which the editor shows", async () => {
    await open("a.txt");
    await open("b.txt");
    await on(strip(), "select", { key: "a.txt" });
    expect(navigations().at(-1)).toEqual({ path: ["a.txt"], replace: false });
    expect(editor().props.doc).toBe("a.txt");
    expect(current()).toBe("a.txt");
  });

  it("names the folder beside a name two open files share", async () => {
    await open("src/a.txt");
    await open("b.txt");
    expect(tab("src/a.txt").label).toBe("a.txt");
    await open("a.txt");
    expect(tab("src/a.txt").label).toBe(s.t("tabWithFolder", { name: "a.txt", folder: "src" }));
    expect(tab("a.txt").label).toBe(s.t("tabWithFolder", { name: "a.txt", folder: "/" }));
  });

  it("a link to a folder opens no tab", async () => {
    await open("a.txt");
    await open("src");
    expect(keys()).toEqual(["a.txt"]);
    expect(current()).toBeUndefined();
  });

  it("keeps an unsaved buffer across a switch, marked by the tab's dot", async () => {
    await open("a.txt");
    const first = editor();
    await on(first, "dirty", { dirty: true, rev: 1 });
    expect(tab("a.txt").dot).toBe(true);
    expect(tab("a.txt").menuContext).toMatchObject({ path: "a.txt", dirty: true });
    await open("b.txt");
    expect(commands("doc.close")).toEqual([]);
    await open("a.txt");
    expect(editor().props.doc).toBe("a.txt");
    expect(tab("a.txt").dot).toBe(true);
    // b.txt was clean: its document was closed when the pane left it, while its editor was there.
    expect(commands("doc.close")).toHaveLength(1);
  });

  it("locks the tab of a file shown read-only", async () => {
    await open("a.txt");
    await on(editor(), "ready", { version: "v", mode: "buffer", lines: 1, eol: "\n", encoding: "windows-1252" });
    await open("b.txt");
    expect(tab("a.txt").lock).toBe(true);
    expect(tab("b.txt").lock).toBe(false);
  });
});

describe("closing tabs", () => {
  it("closing the current clean tab shows its right neighbour, else its left, then none", async () => {
    await open("a.txt");
    await open("b.txt");
    await open("c.txt");
    await open("b.txt");
    const b = editor().id;
    await on(strip(), "close", { key: "b.txt" });
    expect(keys()).toEqual(["a.txt", "c.txt"]);
    expect(current()).toBe("c.txt");
    expect(navigations().at(-1)).toEqual({ path: ["c.txt"], replace: true });
    expect(commands("doc.close")).toContain(b);
    await on(strip(), "close", { key: "c.txt" });
    expect(current()).toBe("a.txt");
    await on(strip(), "close", { key: "a.txt" });
    expect(hasStrip()).toBe(false);
    expect(shell.all("ui-code-editor")).toEqual([]);
    expect(shell.all("ui-text").some((n) => shell.text(n) === s.t("pick"))).toBe(true);
    expect(navigations().at(-1)).toEqual({ path: [], replace: true });
  });

  it("closing another clean tab keeps the current one", async () => {
    await open("a.txt");
    await open("b.txt");
    const before = navigations().length;
    await on(strip(), "close", { key: "a.txt" });
    expect(keys()).toEqual(["b.txt"]);
    expect(current()).toBe("b.txt");
    expect(navigations()).toHaveLength(before);
  });

  it("asks before closing unsaved edits: Cancel keeps the tab and the buffer", async () => {
    await open("a.txt");
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await on(strip(), "close", { key: "a.txt" });
    expect(dialog().props.open).toBe(true);
    await press(s.t("cancel"));
    expect(dialog().props.open).toBe(false);
    expect(keys()).toEqual(["a.txt"]);
    expect(commands("doc.close")).toEqual([]);
  });

  it("Don't save drops the buffer and closes the tab", async () => {
    await open("a.txt");
    await open("b.txt");
    await open("a.txt");
    const a = editor();
    await on(a, "dirty", { dirty: true, rev: 1 });
    await on(strip(), "close", { key: "a.txt" });
    await press(s.t("closeDiscard"));
    expect(commands("doc.close")).toContain(a.id);
    expect(keys()).toEqual(["b.txt"]);
    expect(current()).toBe("b.txt");
    expect(editor().props.doc).toBe("b.txt");
  });

  it("Save closes the tab once saved; a refused save keeps it", async () => {
    await open("a.txt");
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await on(strip(), "close", { key: "a.txt" });
    await press(s.t("closeSave"));
    expect(commands("save.run")).toEqual([editor().id]);
    await on(editor(), "conflict", { theirs: "v2" });
    expect(keys()).toEqual(["a.txt"]);
    await on(strip(), "close", { key: "a.txt" });
    await press(s.t("closeSave"));
    await on(editor(), "saved", { version: "v3", rev: 1 });
    expect(hasStrip()).toBe(false);
  });

  it("an unsaved tab behind another is shown before the question", async () => {
    await open("a.txt");
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await open("b.txt");
    await on(strip(), "close", { key: "a.txt" });
    expect(current()).toBe("a.txt");
    expect(editor().props.doc).toBe("a.txt");
    expect(dialog().props.open).toBe(true);
    // Cancel: back to the file shown before.
    await press(s.t("cancel"));
    expect(current()).toBe("b.txt");
    expect(keys()).toEqual(["a.txt", "b.txt"]);
  });
});

describe("the tab menu and keys", () => {
  beforeEach(async () => {
    await open("a.txt");
    await open("b.txt");
    await open("c.txt");
    await open("b.txt");
  });

  it("offers Close the others and Close to the right only where they close something", () => {
    expect(tab("a.txt").menuContext).toEqual({ path: "a.txt", dirty: false, others: true, right: true });
    expect(tab("c.txt").menuContext).toMatchObject({ right: false });
  });

  it("Close the others keeps the tab the menu was on, current", async () => {
    await menu("tab-close-others", "c.txt");
    expect(keys()).toEqual(["c.txt"]);
    expect(current()).toBe("c.txt");
    expect(editor().props.doc).toBe("c.txt");
  });

  it("Close to the right keeps the current tab when it stays", async () => {
    await menu("tab-close-right", "a.txt");
    expect(keys()).toEqual(["a.txt"]);
    await start();
    await open("a.txt");
    await open("b.txt");
    await open("c.txt");
    await menu("tab-close-right", "b.txt");
    expect(keys()).toEqual(["a.txt", "b.txt"]);
    expect(current()).toBe("b.txt");
  });

  it("Close the others asks for each unsaved one; Cancel stops", async () => {
    await open("a.txt");
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await open("b.txt");
    await menu("tab-close-others", "c.txt");
    expect(current()).toBe("a.txt");
    await press(s.t("cancel"));
    expect(keys()).toEqual(["a.txt", "b.txt", "c.txt"]);
    expect(current()).toBe("b.txt");
    // Asked again, Don't save: all but c.txt close, and c.txt is current.
    await menu("tab-close-others", "c.txt");
    await press(s.t("closeDiscard"));
    expect(keys()).toEqual(["c.txt"]);
    expect(current()).toBe("c.txt");
  });

  it("Save saves the tab's file; Reveal shows it in the Explorer; Close closes it", async () => {
    await on(editor(), "dirty", { dirty: true, rev: 1 });
    await menu("tab-save", "b.txt");
    expect(commands("save.run")).toEqual([editor().id]);
    await menu("tab-reveal", "a.txt");
    const tree = shell.find("ui-tree", (n) => n.props.label === s.t("treeLabel"));
    expect(tree.props.selected).toEqual(["a.txt"]);
    await menu("tab-close", "c.txt");
    expect(keys()).toEqual(["a.txt", "b.txt"]);
  });

  it("Ctrl W closes the current tab; Ctrl Tab and Ctrl Shift Tab go round the tabs", async () => {
    const side = () => shell.find("ui-stack", (n) => Array.isArray(n.props.keys) && n.props.keys.includes("Mod+W"));
    expect(side().props.keys).toEqual(["Mod+W", "Ctrl+Tab", "Ctrl+Shift+Tab"]);
    await on(side(), "key", { name: "Ctrl+Tab", mods: { ctrl: true, shift: false, alt: false, meta: false } });
    expect(current()).toBe("c.txt");
    await on(side(), "key", { name: "Ctrl+Tab", mods: { ctrl: true, shift: false, alt: false, meta: false } });
    expect(current()).toBe("a.txt");
    await on(side(), "key", { name: "Ctrl+Shift+Tab", mods: { ctrl: true, shift: true, alt: false, meta: false } });
    expect(current()).toBe("c.txt");
    await on(side(), "key", { name: "Mod+W", mods: { ctrl: true, shift: false, alt: false, meta: false } });
    expect(keys()).toEqual(["a.txt", "b.txt"]);
    expect(current()).toBe("b.txt");
  });

  it("a drag reorders the tabs, keeping the nodes of those that did not move", async () => {
    const a = strip().children[0];
    await on(strip(), "reorder", { key: "c.txt", to: 0 });
    expect(keys()).toEqual(["c.txt", "a.txt", "b.txt"]);
    expect(strip().children[1]).toBe(a);
  });
});

describe("a rename", () => {
  it("moves the tabs of the file or folder renamed, the current one in the address", async () => {
    await open("src/a.txt");
    await open("b.txt");
    await open("src/a.txt");
    shell.post({ t: "view-event", name: "action", data: { action: "rename", path: "src" } });
    await shell.settle();
    const field = shell.find("ui-text-field", (n) => n.props.label === s.t("pathLabel"));
    await on(field, "input", { value: "lib" });
    await on(shell.find("ui-form-dialog"), "submit", null);
    expect(keys()).toEqual(["lib/a.txt", "b.txt"]);
    expect(current()).toBe("lib/a.txt");
    expect(navigations().at(-1)).toEqual({ path: ["lib", "a.txt"], replace: true });
  });
});
