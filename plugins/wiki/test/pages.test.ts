// The Pages pane against a stand-in shell and backend: the folder tree (folders open and close,
// the page the work area shows marked, the place `wiki.page` on its page rows), the search field, and New page.

import { describe, expect, it, vi } from "vitest";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, type Node } from "./fakeShell.ts";
import "./loadPages.ts";

let shell: FakeShell;

async function start(b: FakeBackend, path: string[] = []): Promise<void> {
  shell = new FakeShell(b.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/pages.ts");
  shell.initPane(path);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name = "press", payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

function sample(): FakeBackend {
  const b = new FakeBackend();
  b.add("Design principles", { id: "d1" });
  b.add("Restarts", { id: "d3", dir: "runner", documentation: "restart the server" });
  b.add("Wiki plugin", { id: "d4", dir: "plugins/specs" });
  b.orphans = [{ page: ".papote/wiki/x.md", path: "wiki/x.md", title: "x" }];
  return b;
}

/** The tree's rows in view, in order, after the shell asks for them. */
async function rows(): Promise<Node[]> {
  await act(shell.one("ui-tree"), "range", { from: 0, to: 100, seq: 1 });
  return shell.all("ui-list-item").sort((a, b) => (a.props.index as number) - (b.props.index as number));
}

const labels = async () => (await rows()).map((n) => n.props.label);

describe("the Pages pane", () => {
  it("lists the top level in a tree, folders closed, with the counts and the wiki's folder", async () => {
    await start(sample());
    expect(await labels()).toEqual(["All pages", "plugins", "runner", "Design principles"]);
    expect(shell.one("ui-tree").props.selected).toEqual(["all"]);
    expect(shell.one("ui-list-item", { key: "folder:runner" }).props.expanded).toBe(false);
    expect(shell.all("ui-link").map((n) => shell.textOf(n))).toEqual(["New page"]);
    expect(shell.text()).toContain("3 pages · 1 unlisted · .papote/wiki");
    expect(shell.byText("ui-link", "New page").props.href).toBe("papote:wiki?new=1");
  });

  it("says a workspace without a folder has none, with a link to where one is chosen", async () => {
    const b = new FakeBackend();
    b.noFolder = true;
    await start(b);
    expect(shell.text()).toContain("This workspace has no folder");
    expect(shell.all("ui-tree")).toEqual([]);
    expect(shell.byText("ui-link", "Choose a folder…").props.href).toBe("papote:settings/this-workspace#workspace-folder");
  });

  it("opens the folders of the page shown and marks it; a folder opens and closes", async () => {
    await start(sample(), ["d4"]);
    expect(await labels()).toEqual(["All pages", "plugins", "specs", "Wiki plugin", "runner", "Design principles"]);
    expect(shell.one("ui-tree").props.selected).toEqual(["page:d4"]);
    await act(shell.one("ui-tree"), "toggle", { key: "folder:plugins", index: 1, expanded: false });
    expect(await labels()).not.toContain("Wiki plugin");

    await act(shell.one("ui-tree"), "select", { key: "folder:runner", index: 2, via: "click", mods: {}, selected: ["folder:runner"] });
    expect(await labels()).toContain("Restarts");
  });

  it("opens the place wiki.page on a page row, with the page's facts, and on a folder row, with its path; All pages has none", async () => {
    await start(sample());
    expect(shell.one("ui-tree").props.menu).toBe("wiki.page");
    await rows();
    expect(shell.one("ui-list-item", { key: "folder:plugins" }).props.menuContext).toEqual({ folder: "plugins" });
    await act(shell.one("ui-tree"), "toggle", { key: "folder:plugins", index: 1, expanded: true });
    await act(shell.one("ui-tree"), "toggle", { key: "folder:plugins/specs", index: 2, expanded: true });
    await rows();
    expect(shell.one("ui-list-item", { key: "folder:plugins/specs" }).props.menuContext).toEqual({ folder: "plugins/specs" });
    expect(shell.one("ui-list-item", { key: "page:d1" }).props.menuContext).toEqual({ id: "d1", name: "Design principles", dir: "", path: ".papote/wiki/design-principles.md" });
    expect(shell.one("ui-list-item", { key: "all" }).props.menuContext).toBeUndefined();
    expect(shell.one("ui-list-item", { key: "folder:runner" }).props.menuContext).toEqual({ folder: "runner" });
  });

  it("opens a page or All pages on a click, and on Enter", async () => {
    await start(sample());
    await act(shell.one("ui-tree"), "select", { key: "page:d1", index: 3, via: "click", mods: {}, selected: ["page:d1"] });
    await act(shell.one("ui-tree"), "select", { key: "all", index: 0, via: "key", mods: {}, selected: ["all"] });
    await act(shell.one("ui-tree"), "activate", { key: "all", index: 0 });
    expect(shell.sent("navigate").map((m) => m.route)).toEqual(["papote:wiki/d1", "papote:wiki"]);
  });

  it("marks another page when the work area moves", async () => {
    await start(sample(), ["d1"]);
    shell.paneContext(["d3"]);
    await shell.settle();
    expect(shell.one("ui-tree").props.selected).toEqual(["page:d3"]);
    expect(await labels()).toContain("Restarts");
  });

  it("searches the wiki as you type, and says when nothing matches", async () => {
    await start(sample());
    const field = shell.one("ui-text-field", { label: "Search the wiki" });
    expect(field.props).toMatchObject({ search: true, labelHidden: true, placeholder: "Search the wiki" });
    await act(field, "input", { value: "server" });
    // The title is the link, with no label of the row's own and no separate Open.
    const row = shell.one("ui-list-item", { key: "d3" });
    expect(row.props.label).toBeUndefined();
    expect(shell.textOf(shell.one("ui-link", { href: "papote:wiki/d3" }))).toBe("Restarts");
    expect(shell.all("ui-link").map((n) => shell.textOf(n))).not.toContain("Open");
    expect(row.props.detail).toBe("runner");
    await act(shell.one("ui-text-field", { label: "Search the wiki" }), "input", { value: "zzz" });
    expect(shell.text()).toContain("No page holds “zzz”.");
    await act(shell.one("ui-text-field", { label: "Search the wiki" }), "input", { value: "" });
    expect(await labels()).toContain("Design principles");
  });

  it("asks one search at a time: keys typed meanwhile are asked once, as the latest query", async () => {
    const b = sample();
    await start(b);
    const field = shell.one("ui-text-field", { label: "Search the wiki" });
    for (const value of ["s", "se", "ser", "serv", "server"]) shell.event(field, "input", { value });
    await shell.settle();
    expect(b.searched).toEqual(["s", "server"]);
    expect(shell.one("ui-list-item", { key: "d3" })).toBeTruthy();
  });

  it("draws once when the wiki is read again with a search shown", async () => {
    await start(sample());
    await act(shell.one("ui-text-field", { label: "Search the wiki" }), "input", { value: "server" });
    const before = shell.records.filter((r) => r.op === "remove").length;
    shell.viewEvent("changed", {});
    await shell.settle();
    expect(shell.records.filter((r) => r.op === "remove").length - before).toBe(1);
    expect(shell.one("ui-list-item", { key: "d3" })).toBeTruthy();
  });
});
