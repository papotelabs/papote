// The tab view (views/tab.ts) run against a stand-in shell (fakeShell.ts): what the shell holds
// after the person switches between the Explorer and the Search side, and that the view never
// sends a record naming a node the shell does not hold (the shell refuses it: `bad-node`).

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");

const listings: Record<string, unknown> = {
  "": { path: "", entries: [{ name: "src", dir: true }, { name: "README.md", dir: false, size: 10 }, { name: "package.json", dir: false, size: 20 }] },
  src: { path: "src", entries: [{ name: "main.rs", dir: false, size: 30 }] },
};

let shell: FakeShell;

/** Closes the view as the shell closes it: left running, its disk watch polls on a real timer during a later test. */
async function close(): Promise<void> {
  shell.post({ t: "dispose" });
  await shell.settle();
}

/** Starts a fresh copy of the tab view on a fresh shell. */
async function start(size = "regular"): Promise<void> {
  if (shell) await close();
  shell = new FakeShell({
    "tree.list": ({ path }) => listings[String(path)] ?? Promise.reject(new Error("no such folder")),
    "search.run": () => ({ files: [{ path: "src/main.rs", count: 2 }, { path: "README.md", count: 1 }], matches: 3 }),
    "search.file": ({ path }) => ({ path, matches: [{ line: 1, text: "fn main() {}" }] }),
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(undefined, size);
  await shell.settle();
}

const explorerTree = () => shell.find("ui-tree", (n) => n.props.label === s.t("treeLabel"));
const searchList = () => shell.find("ui-tree", (n) => n.props.label === s.t("searchResults"));
const treeShown = () => shell.all("ui-tree").some((n) => n.props.label === s.t("treeLabel"));

async function showSide(key: "explorer" | "search"): Promise<void> {
  shell.event(shell.find("ui-tabs"), "select", { key });
  await shell.settle();
}

async function searchFor(query: string): Promise<void> {
  const field = shell.find("ui-text-field", (n) => n.props.label === s.t("searchLabel"));
  shell.event(field, "submit", { value: query });
  await shell.settle();
}

/** A new environment from the shell: a resize, or a locale (which relabels every part). */
async function environment(size: string, locale = "en"): Promise<void> {
  shell.post({ t: "init", api: 1, slot: "shell.tab", context: {}, theme: { mode: "light", tokens: {} }, locale, size });
  await shell.settle();
}

beforeEach(async () => {
  await start();
});

afterEach(close);

describe("the Files tab's sides", () => {
  it("starts with the workspace folder in the Explorer and no refused record", () => {
    expect(shell.rows(explorerTree())).toEqual(["src", "package.json", "README.md"]);
    expect(explorerTree().props.count).toBe(3);
    expect(shell.refused).toEqual([]);
  });

  it("starts in a compact slot, resized at once, with no refused record", async () => {
    await start("compact");
    await environment("regular");
    await environment("compact");
    expect(shell.refused).toEqual([]);
  });

  it("shows the Search side in place of the Explorer", async () => {
    await showSide("search");
    expect(treeShown()).toBe(false);
    expect(searchList().props.count).toBe(0);
    expect(shell.refused).toEqual([]);
  });

  it("still shows the tree after Explorer → Search → Explorer", async () => {
    await showSide("search");
    await showSide("explorer");
    expect(shell.rows(explorerTree())).toEqual(["src", "package.json", "README.md"]);
    expect(explorerTree().props.count).toBe(3);
    expect(shell.refused).toEqual([]);
  });

  it("keeps an opened folder and the tree's events across a switch", async () => {
    shell.event(explorerTree(), "toggle", { key: "src", index: 0, expanded: true });
    await shell.settle();
    await showSide("search");
    await showSide("explorer");
    expect(shell.rows(explorerTree())).toEqual(["src", "main.rs", "package.json", "README.md"]);
    shell.event(explorerTree(), "toggle", { key: "src", index: 0, expanded: false });
    await shell.settle();
    expect(shell.rows(explorerTree())).toEqual(["src", "package.json", "README.md"]);
    expect(shell.refused).toEqual([]);
  });

  it("keeps the search, its options and its results across a switch", async () => {
    await showSide("search");
    shell.event(shell.find("ui-toolbar", (n) => n.props.label === s.t("searchOptions")), "press", { key: "case" });
    await shell.settle();
    await searchFor("main");
    expect(shell.rows(searchList())).toEqual(["main.rs", "README.md"]);
    await showSide("explorer");
    await showSide("search");
    expect(shell.rows(searchList())).toEqual(["main.rs", "README.md"]);
    expect(shell.find("ui-text-field", (n) => n.props.label === s.t("searchLabel")).props.value).toBe("main");
    const items = shell.find("ui-toolbar", (n) => n.props.label === s.t("searchOptions")).props.items as { key: string; pressed: boolean }[];
    expect(items.map((i) => [i.key, i.pressed])).toEqual([["case", true], ["regex", false]]);
    expect(shell.refused).toEqual([]);
  });

  it("never sends a setProp (or any record) to a node the shell does not hold, across switches, relabels and resizes", async () => {
    await environment("compact", "fr");
    await showSide("search");
    await searchFor("main");
    await environment("regular", "en");
    await showSide("explorer");
    await environment("wide", "fr");
    shell.event(explorerTree(), "toggle", { key: "src", index: 0, expanded: true });
    await shell.settle();
    await showSide("search");
    await environment("compact", "en");
    await showSide("explorer");
    await showSide("search");
    await showSide("explorer");
    // Relabels and redraws did send props to both sides while each was shown.
    expect(shell.records.filter((r) => r.op === "prop" && r.name === "label").length).toBeGreaterThan(10);
    expect(shell.refused).toEqual([]);
    expect(shell.rows(explorerTree())).toEqual(["src", "main.rs", "package.json", "README.md"]);
  });

  it("opens a file's folder in the hidden Explorer and shows it when switched back", async () => {
    await showSide("search");
    shell.post({ t: "context", context: { tab: "files", path: ["src", "main.rs"], query: {} } });
    await shell.settle();
    expect(shell.refused).toEqual([]);
    await showSide("explorer");
    expect(shell.rows(explorerTree())).toEqual(["src", "main.rs", "package.json", "README.md"]);
    expect(explorerTree().props.selected).toEqual(["src/main.rs"]);
  });
});

describe("the side's insets", () => {
  /** The box holding `child` (the one whose children name it). */
  const parentOf = (child: string) => [...shell.walk()].find((n) => n.children.includes(child));
  const padded = (n: { props: Record<string, unknown> }) => ["pad", "padInline", "padBlock"].some((k) => n.props[k] !== undefined);

  it("runs the Explorer | Search tabs flush to the side's edges, no gap under them", () => {
    const side = parentOf(shell.find("ui-tabs").id);
    expect(side?.tag).toBe("ui-stack");
    expect(side?.props).toEqual({ gap: 0 });
    // The Explorer's header sits right under the tabs: the box holding it has no gap either.
    expect(shell.find("ui-tabs").children.map((id) => shell.nodes.get(id)?.props.key)).toEqual(["explorer", "search"]);
    expect(parentOf(shell.find("ui-page-header").id)?.props).toEqual({ gap: 0 });
    let up = side;
    while (up && up.tag !== "ui-splitter") {
      expect(padded(up)).toBe(false);
      up = parentOf(up.id);
    }
  });

  it("heads the Explorer with a page header holding its actions, and pads the Search field only a little", async () => {
    const header = shell.find("ui-page-header", (n) => n.props.icon === "folder");
    expect(header.props.title).toBe(s.t("explorerTitle"));
    const toolbar = shell.find("ui-page-toolbar", (n) => header.children.includes(n.id));
    expect(toolbar.children.map((id) => shell.nodes.get(id)?.props.icon)).toEqual(["file-plus", "folder-plus", "locate", "settings", "refresh-cw"]);
    expect(padded(parentOf(header.id)!)).toBe(false);
    await showSide("search");
    const fieldRow = parentOf(shell.find("ui-text-field", (n) => n.props.label === s.t("searchLabel")).id);
    expect(fieldRow?.tag).toBe("ui-row");
    expect(parentOf(fieldRow!.id)?.props).toMatchObject({ padInline: 3, padBlock: 1 });
  });
});
