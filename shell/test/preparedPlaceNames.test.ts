// Places and scopes in words: Settings › Prepared conversations names a place from the plugins'
// names (never its raw id when a name is known), Settings › Keyboard shortcuts a scope.

import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { describe, expect, it } from "vitest";
import { scopeName } from "../src/keys/scopeWords";
import { placeLabel, placeNamesOf, placesOf } from "../src/state/preparedSettings";
import { presetFixture } from "./preparedFixtures";

function plugin(id: string, name: string, over: Partial<PluginView> = {}): PluginView {
  const added = { plugin: id, addedAt: 1 } as unknown as PluginGrant;
  return {
    id, name, version: "0.1.0", description: "", added, state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {}, ...over,
  };
}

const snapshot: PluginsSnapshot = {
  plugins: {
    files: plugin("files", "Files"),
    docker: plugin("docker", "Docker"),
    git: plugin("git", "Git", {
      tabs: [{ id: "Git", title: "Source control", view: "v.js" }],
      panes: [{ id: "changes", title: "Changes", bar: "tab:git", view: "p.js" }],
    }),
  },
};
const names = placeNamesOf(snapshot);

describe("a place in words", () => {
  it("names Papote's places, a plugin's offer, tab and pane from the plugins' names", () => {
    expect(placeLabel("start", names)).toBe("Start (new conversation)");
    expect(placeLabel("conversation/message", names)).toBe("A message");
    expect(placeLabel("files.editor-selection", names)).toBe("Files: editor selection");
    expect(placeLabel("docker.log", names)).toBe("Docker: log");
    expect(placeLabel("tab:git", names)).toBe("Source control tab");
    expect(placeLabel("tab:git/title", names)).toBe("Header of the Source control tab");
    expect(placeLabel("tab:files", names)).toBe("Files tab");
    expect(placeLabel("pane:git:changes/title", names)).toBe("Git: Changes pane");
    expect(placeLabel("pane:git:changes/item", names)).toBe("Git: An item of the Changes pane");
  });

  it("puts an unknown plugin's id or a bare pane id in words, and keeps any other place as written", () => {
    expect(placeLabel("gone.some_offer")).toBe("gone: some offer");
    expect(placeLabel("pane:x/title")).toBe("x pane");
    expect(placeLabel("tab:wiki-pages")).toBe("wiki pages tab");
    expect(placeLabel("conversation/item")).toBe("conversation/item");
  });

  it("names a tab two plugins lend after the one the router opens, not the one added first", () => {
    const added = (id: string, at: number) => ({ plugin: id, addedAt: at }) as unknown as PluginGrant;
    const shared = (id: string, title: string, at: number) => plugin(id, id, { added: added(id, at), tabs: [{ id: "shared", title, view: "v.js" }] });
    const both = placeNamesOf({ plugins: { zebra: shared("zebra", "Zebra view", 1), alpha: shared("alpha", "Alpha view", 2) } });
    expect(placeLabel("tab:shared/title", both)).toBe("Header of the Alpha view tab");
  });

  it("gives the editor's places their words and a plugin preset's source its plugin's name", () => {
    const docker = presetFixture("docker.logs", { places: ["docker.log", "docker.events"] });
    const places = placesOf(snapshot, [docker], []);
    expect(places.find((p) => p.place === "docker.log")).toMatchObject({ label: "Docker: log", plugin: "Docker" });
    expect(places.find((p) => p.place === "docker.events")).toMatchObject({ label: "Docker: events", plugin: "Docker" });
    expect(placeLabel("new-menu", names)).toBe("New menu (＋ New ▾)");
  });
});

describe("a key scope in words", () => {
  const defs = [{ owner: "files", ownerName: "Files" }];
  it("names Papote's scopes and a plugin's from its owner's name", () => {
    expect(scopeName("global", defs)).toBe("Everywhere");
    expect(scopeName("palette", defs)).toBe("Command palette");
    expect(scopeName("editor", defs)).toBe("Text editors");
    expect(scopeName("list", defs)).toBe("Lists");
    expect(scopeName("files.tree-view", defs)).toBe("Files: tree view");
    expect(scopeName("gone.panel", defs)).toBe("gone: panel");
  });

  it("keeps a scope with nothing to put in words as it is", () => {
    expect(scopeName("odd", defs)).toBe("odd");
    expect(scopeName(".x", defs)).toBe(".x");
    expect(scopeName("files.", defs)).toBe("files.");
    expect(scopeName("files.--", defs)).toBe("Files: --");
  });
});
