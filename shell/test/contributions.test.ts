import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { describe, expect, it } from "vitest";
import {
  addedPlugins,
  commandList,
  linkOwners,
  menuBlocks,
  normalizePlace,
  openFile,
  openPane,
  pickViewer,
  rightPanes,
  searchProviders,
  tabPanes,
  viewersFor,
} from "../src/plugins/contributions";
import { pluginTabs } from "../src/plugins/slots";
import { NO_FACTS } from "../src/plugins/when";

function grant(id: string, addedAt: number): PluginGrant {
  return { plugin: id, version: "0.1.0", permissions: {} as PluginGrant["permissions"], programPaths: {},
    programChecks: [], backend: "wasm", componentSha256: null, addedAt, allowedTools: [], power: false };
}

function plugin(id: string, addedAt: number, over: Partial<PluginView> = {}): PluginView {
  return {
    id, name: id.toUpperCase(), version: "0.1.0", description: "", added: grant(id, addedAt), state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {}, ...over,
  };
}
const snapshot = (...plugins: PluginView[]): PluginsSnapshot => ({ plugins: Object.fromEntries(plugins.map((p) => [p.id, p])) });

const files = plugin("files", 1, {
  tabs: [{ id: "files", title: "Files", view: "tab.js" }],
  links: [{ scheme: "file", handler: "resolve" }],
  panes: [
    { id: "search", title: "Search", bar: "tab:files", view: "s.js", order: 2 },
    { id: "explorer", title: "Explorer", bar: "tab:files", view: "e.js", order: 1 },
  ],
  commands: [{ id: "rename", title: "Rename…", keys: ["F2"], handler: "rename", global: false }],
  menus: [
    { id: "copy", place: "files.tree-row", title: "Copy path", handler: "copy", priority: 0, danger: false },
    { id: "rename", place: "files.tree-row", command: "rename", group: "edit", priority: 0, danger: false },
    { id: "delete", place: "files.tree-row", title: "Delete", handler: "del", group: "edit", priority: 5, danger: true },
    { id: "only-rs", place: "files.tree-row", title: "Rust only", handler: "r", priority: 0, danger: false, when: { context: { path: "**/*.rs" } } },
    { id: "explorer-title", place: "pane:explorer/title", title: "Collapse all", handler: "collapse", priority: 0, danger: false },
  ],
  viewers: [{ id: "image", title: "Image", match: { mime: ["image/*"], glob: [] }, view: "img.js", priority: 0 }],
});
const git = plugin("git", 2, {
  panes: [
    { id: "changes", title: "Changes", bar: "tab:Files", view: "c.js" },
    { id: "history", title: "History", bar: "right", view: "h.js" },
    { id: "hidden", title: "Hidden", bar: "tab:files", view: "x.js", when: { workspaceHas: [".git"] } },
  ],
  menus: [{ id: "blame", place: "files.tree-row", title: "Blame", handler: "blame", priority: 0, danger: false }],
  links: [{ scheme: "file", handler: "nope" }],
  workspaceHas: { ".git": false },
});
const tables = plugin("tables", 3, {
  viewers: [
    { id: "grid", title: "Grid", match: { mime: ["text/csv"], glob: [] }, view: "g.js", priority: 0 },
    { id: "csv", title: "CSV", match: { mime: [], glob: ["*.csv"] }, view: "c.js", priority: 0 },
    { id: "big", title: "Big", match: { mime: [], glob: ["*.csv"] }, view: "b.js", priority: 3 },
  ],
  commands: [
    { id: "open", title: "Open table", keys: [], link: "/w/dev/tables", global: false },
    { id: "md", title: "Only for md", keys: [], handler: "x", global: false, when: { file: "**/*.md" } },
  ],
  search: [{ id: "rows", title: "Rows", handler: "search" }],
});
const snap = snapshot(tables, git, files);

describe("plugin order and links", () => {
  it("orders added plugins by when they were added, leaving out the ones not added", () => {
    const off = plugin("zzz", 0, { added: null });
    expect(addedPlugins(snapshot(tables, git, files, off)).map((p) => p.id)).toEqual(["files", "git", "tables"]);
  });

  it("gives a scheme to the first plugin added that claims it", () => {
    expect(linkOwners(snap).get("file")?.plugin.id).toBe("files");
  });

  it("knows the open file only in the tab of the file: links' owner", () => {
    expect(openFile(snap, "files", ["src", "main.rs"])).toBe("src/main.rs");
    expect(openFile(snap, "files", [])).toBeNull();
    expect(openFile(snap, "other", ["a"])).toBeNull();
    expect(openFile(snapshot(git), "files", ["a"])).toBeNull();
  });
});

describe("panes", () => {
  const tab = pluginTabs(snap)[0] ?? null;

  it("lists a tab's panes by order, the owner's first, leaving out those whose when fails", () => {
    expect(tabPanes(snap, tab, NO_FACTS).map((p) => p.key)).toEqual(["files:explorer", "files:search", "git:changes"]);
    expect(tabPanes(snap, null, NO_FACTS)).toEqual([]);
  });

  it("lists the right bar's panes", () => {
    expect(rightPanes(snap, NO_FACTS).map((p) => p.key)).toEqual(["git:history"]);
  });

  it("opens the first pane without ?pane, the named one, or none for an unknown one", () => {
    const panes = tabPanes(snap, tab, NO_FACTS);
    expect(openPane(panes, null)?.key).toBe("files:explorer");
    expect(openPane(panes, "git:changes")?.key).toBe("git:changes");
    expect(openPane(panes, "git:gone")).toBeNull();
  });
});

describe("menus", () => {
  it("normalizes a plugin's places as the shell opens them", () => {
    expect(normalizePlace("files", "pane:explorer/title")).toBe("pane:files:explorer/title");
    expect(normalizePlace("git", "pane:files:explorer/item")).toBe("pane:files:explorer/item");
    expect(normalizePlace("git", "tab:Files/title")).toBe("tab:files/title");
    expect(normalizePlace("git", "files.tree-row")).toBe("files.tree-row");
  });

  it("groups by plugin, the owner's block first; groups as first declared, priority first inside", () => {
    const blocks = menuBlocks(snap, "files.tree-row", { path: "a.md", dir: false }, null, "files");
    expect(blocks.map((b) => b.plugin.id)).toEqual(["files", "git"]);
    expect(blocks[0]?.groups.map((g) => g.map((i) => i.entry.id))).toEqual([["copy"], ["delete", "rename"]]);
    const rename = blocks[0]?.groups[1]?.[1];
    expect(rename?.title).toBe("Rename…");
    expect(rename?.keys).toEqual(["F2"]);
    expect(rename?.command?.id).toBe("rename");
    const fromGit = menuBlocks(snap, "files.tree-row", {}, null, "git");
    expect(fromGit.map((b) => b.plugin.id)).toEqual(["git", "files"]);
  });

  it("shows an item whose when.context holds for the item it opened on", () => {
    const rs = menuBlocks(snap, "files.tree-row", { path: "src/a.rs" }, null, "files");
    expect(rs[0]?.groups[0]?.map((i) => i.entry.id)).toEqual(["copy", "only-rs"]);
  });

  it("finds a bare pane place under its plugin, and nothing for a failed plugin", () => {
    expect(menuBlocks(snap, "pane:files:explorer/title", {}, null, "files")[0]?.groups[0]?.[0]?.title).toBe("Collapse all");
    const failed = snapshot({ ...files, state: "failed" });
    expect(menuBlocks(failed, "files.tree-row", {}, null, "files")).toEqual([]);
  });
});

describe("viewers", () => {
  it("ranks a glob over an exact mime over a type/* mime, then priority", () => {
    const csv = viewersFor(snap, { name: "a.csv", path: "data/a.csv", mime: "text/csv; charset=utf-8" });
    expect(csv.map((v) => v.key)).toEqual(["tables.big", "tables.csv", "tables.grid"]);
    expect(viewersFor(snap, { name: "x.png", mime: "image/png" }).map((v) => v.key)).toEqual(["files.image"]);
    expect(viewersFor(snap, { name: "x.bin", mime: "" })).toEqual([]);
  });

  it("picks the person's choice when it matches, else the best", () => {
    const target = { name: "a.csv", mime: "text/csv" };
    expect(pickViewer(snap, target, "tables.grid")?.key).toBe("tables.grid");
    expect(pickViewer(snap, target, "files.image")?.key).toBe("tables.big");
    expect(pickViewer(snap, target, null)?.key).toBe("tables.big");
  });
});

describe("commands and search", () => {
  it("lists commands whose when holds, keyed <plugin>.<id>", () => {
    expect(commandList(snap, NO_FACTS).map((c) => c.key)).toEqual(["files.rename", "tables.open"]);
    expect(commandList(snap, { file: "a.md" }).map((c) => c.key)).toEqual(["files.rename", "tables.open", "tables.md"]);
  });

  it("lists the search providers", () => {
    expect(searchProviders(snap, NO_FACTS).map((s) => s.key)).toEqual(["tables.rows"]);
  });
});
