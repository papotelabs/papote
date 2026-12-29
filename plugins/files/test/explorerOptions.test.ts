// The Explorer's header (views/explorerHeader.ts, treeOptions.ts), run in the tab view against the
// stand-in shell: Reveal open file selects the file shown in the tree, and the settings menu lists
// or hides the ignored and the hidden entries, keeping the choice in the view's store.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { TREE_OPTIONS_KEY } from "../views/treeOptions.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");

const listings: Record<string, unknown> = {
  "": {
    path: "",
    entries: [
      { name: "src", dir: true },
      { name: "dist", dir: true, excluded: "gitignore" },
      { name: ".env", dir: false, size: 1 },
      { name: "a.md", dir: false, size: 10 },
      { name: "debug.log", dir: false, size: 1, excluded: "exclude" },
    ],
  },
  src: { path: "src", entries: [{ name: "main.rs", dir: false, size: 30 }] },
};

let shell: FakeShell;

async function start(kept?: unknown): Promise<void> {
  shell = new FakeShell({
    "tree.list": ({ path }) => listings[String(path)] ?? Promise.reject(new Error("no such folder")),
    "file.info": ({ path }) => ({ path, size: 10, binary: false, tooLarge: false, maxOpenMB: 8 }),
    "editor.open": () => ({ version: "v1", size: 10, lines: 1, eol: "\n", encoding: "utf-8", mode: "buffer", text: "x" }),
  });
  if (kept !== undefined) shell.state.set(TREE_OPTIONS_KEY, kept);
  shell.install();
  vi.spyOn(console, "warn").mockImplementation(() => {});
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
}

beforeEach(async () => {
  await start();
});

afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
  vi.restoreAllMocks();
});

const tree = () => shell.find("ui-tree", (n) => n.props.label === s.t("treeLabel"));
const toolbar = () => shell.find("ui-page-toolbar", (n) => n.props.label === s.t("explorerActions"));
const LABELS = { reveal: "revealFile", settings: "treeSettings", refresh: "refreshTree" } as const;
const button = (key: keyof typeof LABELS) => shell.one("ui-icon-button", { label: s.t(LABELS[key]) });
const items = () => toolbar().children.map((id) => shell.nodes.get(id));
const rows = () => [...shell.rows(tree())].sort();
const menu = () => shell.find("ui-menu");
const choice = (label: string) => shell.find("ui-menu-item", (n) => n.props.label === label);

async function press(key: string): Promise<void> {
  shell.event(button(key as keyof typeof LABELS), "press", {});
  await shell.settle();
}

async function open(path: string[]): Promise<void> {
  shell.post({ t: "context", context: { tab: "files", path, query: {} } });
  await shell.settle();
}

describe("the Explorer's header", () => {
  it("has New file, New folder, Reveal, the settings cog and Refresh, with accessible labels, and folds rather than cut its title", () => {
    expect(items().map((n) => [n?.tag, n?.props.icon, n?.props.label, n?.props.disabled])).toEqual([
      ["ui-icon-button", "file-plus", s.t("newFileTitle"), undefined],
      ["ui-icon-button", "folder-plus", s.t("newFolderTitle"), undefined],
      ["ui-icon-button", "locate", s.t("revealFile"), true],
      ["ui-icon-button", "settings", s.t("treeSettings"), undefined],
      ["ui-icon-button", "refresh-cw", s.t("refreshTree"), undefined],
    ]);
    expect(menu().props.label).toBe(s.t("treeSettings"));
    // A short title, the tree keeping its full name; no `nowrap`: narrow, the buttons take a row of their own.
    expect(shell.find("ui-page-header", (n) => n.props.icon === "folder").props.title).toBe("Files");
    expect([tree().props.label, toolbar().props.nowrap]).toEqual(["Workspace files", undefined]);
  });

  it("New file and New folder ask a path in the selected folder, else the selected file's folder, else the workspace folder", async () => {
    const dialog = () => shell.find("ui-form-dialog");
    const asked = async (label: string): Promise<unknown[]> => {
      shell.event(shell.one("ui-icon-button", { label }), "press", {});
      await shell.settle();
      const field = shell.find("ui-text-field", (n) => dialog().children.includes(n.id));
      return [dialog().props.open, dialog().props.title, field.props.value];
    };
    expect(await asked(s.t("newFileTitle"))).toEqual([true, s.t("newFileTitle"), ""]);
    shell.select(tree(), "src", "key");
    expect(await asked(s.t("newFolderTitle"))).toEqual([true, s.t("newFolderTitle"), "src/"]);
    shell.event(tree(), "toggle", { key: "src", index: 0, expanded: true });
    await shell.settle();
    shell.select(tree(), "src/main.rs", "key");
    expect(await asked(s.t("newFileTitle"))).toEqual([true, s.t("newFileTitle"), "src/"]);
    shell.select(tree(), "a.md", "key");
    expect(await asked(s.t("newFileTitle"))).toEqual([true, s.t("newFileTitle"), ""]);
  });

  it("anchors the settings menu to the cog button, a mounted node, not the toolbar", () => {
    expect(menu().props.anchor).toBe(button("settings").id);
    expect(menu().props.anchor).not.toBe(toolbar().id);
  });

  it("enables Reveal while a file is open, and disables it again when none is", async () => {
    await open(["a.md"]);
    expect(button("reveal").props.disabled).toBe(false);
    await open([]);
    expect(button("reveal").props.disabled).toBe(true);
  });

  it("reveals the open file: opens its folders, selects its row and scrolls to it", async () => {
    await open(["src", "main.rs"]);
    shell.event(tree(), "toggle", { key: "src", index: 1, expanded: false });
    await shell.settle();
    expect(rows()).not.toContain("main.rs");
    await press("reveal");
    expect(rows()).toContain("main.rs");
    expect(tree().props.selected).toEqual(["src/main.rs"]);
    expect(tree().props.focusKey).toBe("src/main.rs");
    expect(tree().props.scrollTo).toMatchObject({ align: "nearest" });
    expect(shell.refused).toEqual([]);
  });

  it("does nothing on Reveal when no file is open", async () => {
    const before = shell.records.length;
    await press("reveal");
    expect(shell.records.slice(before).filter((r) => r.op === "prop" && r.name === "selected")).toEqual([]);
  });
});

describe("the tree settings menu", () => {
  it("opens from the cog, with both options on at first", async () => {
    expect(menu().props.open).toBe(false);
    await press("settings");
    expect(menu().props.open).toBe(true);
    expect([choice(s.t("showIgnored")).props.checked, choice(s.t("showHidden")).props.checked]).toEqual([true, true]);
    expect(rows()).toEqual([".env", "a.md", "debug.log", "dist", "src"]);
  });

  it("hides and shows the ignored entries, and keeps the choice", async () => {
    await press("settings");
    shell.event(choice(s.t("showIgnored")), "select", {});
    await shell.settle();
    expect(rows()).toEqual([".env", "a.md", "src"]);
    expect(choice(s.t("showIgnored")).props.checked).toBe(false);
    expect(shell.state.get(TREE_OPTIONS_KEY)).toEqual({ showIgnored: false, showHidden: true });
    shell.event(choice(s.t("showIgnored")), "select", {});
    await shell.settle();
    expect(rows()).toHaveLength(5);
    expect(shell.state.get(TREE_OPTIONS_KEY)).toEqual({ showIgnored: true, showHidden: true });
  });

  it("hides the hidden (dot) entries", async () => {
    shell.event(choice(s.t("showHidden")), "select", {});
    await shell.settle();
    expect(rows()).toEqual(["a.md", "debug.log", "dist", "src"]);
    expect(shell.state.get(TREE_OPTIONS_KEY)).toEqual({ showIgnored: true, showHidden: false });
  });

  it("can be opened again after the shell closed it", async () => {
    await press("settings");
    shell.event(menu(), "close", {});
    await shell.settle();
    expect(menu().props.open).toBe(false);
    await press("settings");
    expect(menu().props.open).toBe(true);
  });

  it("comes back with the remembered choices, applied to the first listing", async () => {
    shell.post({ t: "dispose" });
    await shell.settle();
    await start({ showIgnored: false, showHidden: false });
    expect(rows()).toEqual(["a.md", "src"]);
    expect([choice(s.t("showIgnored")).props.checked, choice(s.t("showHidden")).props.checked]).toEqual([false, false]);
  });

  it("falls back to showing everything when the store holds nonsense", async () => {
    shell.post({ t: "dispose" });
    await shell.settle();
    await start("nope");
    expect(rows()).toHaveLength(5);
  });
});
