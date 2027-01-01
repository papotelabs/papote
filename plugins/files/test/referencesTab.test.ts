// Find references in the tab view (views/tab.ts), against the stand-in shell (fakeShell.ts): the
// editor's `references` event switches the side to Search and lists the places by file; a line
// (Enter, or a plain click) opens the file there; the header's button goes back to the text search.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");

let shell: FakeShell;

beforeEach(async () => {
  shell = new FakeShell({
    "tree.list": () => ({ path: "", entries: ["a.ts", "b.ts"].map((name) => ({ name, dir: false, size: 1 })) }),
    "file.info": ({ path }) => ({ path, size: 1, binary: false, tooLarge: false, maxOpenMB: 8 }),
    "editor.open": () => ({ version: "v1", size: 10, lines: 100, eol: "\n", encoding: "utf-8", mode: "buffer", text: "x" }),
    "search.run": () => ({ files: [{ path: "a.ts", count: 1 }], matches: 1 }),
    "search.file": ({ path }) => ({ path, matches: [{ line: 1, text: "x" }] }),
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
  shell.post({ t: "context", context: { tab: "files", path: ["a.ts"], query: {} } });
  await shell.settle();
});

afterEach(async () => {
  try {
    expect(shell.refused).toEqual([]);
  } finally {
    shell.post({ t: "dispose" });
    await shell.settle();
  }
});

const found = {
  path: "a.ts", line: 1, col: 0, word: "run",
  items: [
    { path: "b.ts", line: 9, col: 2, text: "  run(x);" },
    { path: "a.ts", line: 5, col: 4, text: "function run() {}" },
    { path: "b.ts", line: 2, text: "run();" },
  ],
};

const editor = () => shell.find("ui-code-editor");
const refsList = () => shell.find("ui-tree", (n) => n.props.label === s.t("referencesResults"));
const searchList = () => shell.find("ui-tree", (n) => n.props.label === s.t("searchResults"));
const clearButton = () => shell.find("ui-button", (n) => shell.text(n) === s.t("referencesClear"));
const texts = () => shell.all("ui-text").map((n) => shell.text(n));

async function findReferences(payload: unknown = found): Promise<void> {
  shell.event(editor(), "references", payload);
  await shell.settle();
}

describe("Find references in the Search side", () => {
  it("switches to the Search side and lists the places by file, with a header", async () => {
    await findReferences();
    expect(shell.find("ui-tab", (n) => n.props.key === "search").props.current).toBe(true);
    expect(texts()).toContain(s.t("referencesTo", { word: "run" }));
    expect(texts()).toContain(s.plural("referencesCount", 3, { files: s.plural("files", 2) }));
    expect(shell.rows(refsList())).toEqual(["b.ts", `${s.count(2)}: run();`, `${s.count(9)}: run(x);`, "a.ts", `${s.count(5)}: function run() {}`]);
  });

  it("opens the file at the line of the row picked, and folds a file", async () => {
    await findReferences();
    const rows = shell.all("ui-list-item");
    const row = rows.find((n) => String(n.props.label).includes("function run"));
    expect(row).toBeDefined();
    shell.event(refsList(), "activate", { key: String(row?.props.key) });
    await shell.settle();
    const nav = shell.messages.filter((m) => (m as { t: string }).t === "navigate").at(-1) as { path?: string[]; query?: Record<string, string> };
    expect(nav).toMatchObject({ path: ["a.ts"], query: { line: "5" } });
    shell.event(refsList(), "toggle", { key: "b.ts", index: 0, expanded: false });
    await shell.settle();
    expect(refsList().props.count).toBe(3);
  });

  it("opens the file at the line on a plain click on a line row, and hides or shows a file's lines on a click on its row", async () => {
    await findReferences();
    const line = shell.all("ui-list-item").find((n) => String(n.props.label).includes("run(x)"));
    const navs = () => shell.messages.filter((m) => (m as { t: string }).t === "navigate") as { path?: string[]; query?: Record<string, string> }[];
    const click = (key: string) => shell.event(refsList(), "select", { key, index: 0, via: "click", mods: { ctrl: false, shift: false, alt: false }, selected: [key] });
    const before = navs().length;
    click("b.ts");
    await shell.settle();
    expect(navs()).toHaveLength(before);
    expect(refsList().props.count).toBe(3);
    click("b.ts");
    await shell.settle();
    expect(refsList().props.count).toBe(5);
    click(String(line?.props.key));
    await shell.settle();
    expect(navs().at(-1)).toMatchObject({ path: ["b.ts"], query: { line: "9" } });
  });

  it("says when there are none, and keeps what it had for a payload that is not one", async () => {
    await findReferences({ word: "zip", items: [] });
    expect(texts()).toContain(s.t("referencesNone"));
    await findReferences("nope");
    expect(texts()).toContain(s.t("referencesTo", { word: "zip" }));
  });

  it("goes back to the text search, with its query, on the header's button", async () => {
    shell.event(shell.find("ui-tabs"), "select", { key: "search" });
    await shell.settle();
    shell.event(shell.find("ui-text-field", (n) => n.props.label === s.t("searchLabel")), "submit", { value: "x" });
    await shell.settle();
    await findReferences();
    expect(shell.all("ui-text-field").some((n) => n.props.label === s.t("searchLabel"))).toBe(false);
    shell.event(clearButton(), "press", {});
    await shell.settle();
    expect(shell.find("ui-text-field", (n) => n.props.label === s.t("searchLabel")).props.value).toBe("x");
    expect(shell.rows(searchList())).toEqual(["a.ts"]);
  });

  it("gives way to the search field, focused, on Ctrl Shift F", async () => {
    await findReferences();
    shell.post({ t: "view-event", name: "action", data: { action: "search-files" } });
    await shell.settle();
    expect(texts()).not.toContain(s.t("referencesTo", { word: "run" }));
    expect(shell.find("ui-text-field", (n) => n.props.label === s.t("searchLabel")).props.autoFocus).toBe(true);
  });

  it("is replaced by a new search, and survives a switch of side", async () => {
    await findReferences();
    shell.event(shell.find("ui-tabs"), "select", { key: "explorer" });
    await shell.settle();
    shell.event(shell.find("ui-tabs"), "select", { key: "search" });
    await shell.settle();
    expect(texts()).toContain(s.t("referencesTo", { word: "run" }));
    await findReferences({ word: "other", items: [{ path: "a.ts", line: 1 }] });
    expect(texts()).toContain(s.t("referencesTo", { word: "other" }));
  });

  it("draws a file row as the text search does: its name, then its folder dimmed, then its count", async () => {
    await findReferences({ word: "w", items: [{ path: "src/deep/c.ts", line: 2, text: "w();" }] });
    const file = shell.find("ui-list-item", (n) => n.props.key === "src/deep/c.ts");
    expect(file.props.label).toBe("c.ts");
    expect(file.children.map((id) => shell.text(shell.nodes.get(id)!))).toEqual(["src/deep", s.count(1)]);
  });
});
