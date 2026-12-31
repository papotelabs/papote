import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { PluginGrant } from "@bindings/PluginGrant";
import { describe, expect, it } from "vitest";
import {
  changeOf, coreFacts, groupPresets, hiddenEdit, matchesFilter, placeCounts, placesOf, placesOfPreset, wandEdit, wandPlaces,
} from "../src/state/preparedSettings";
import { presetFixture as preset } from "./preparedFixtures";

function grant(id: string): PluginGrant {
  return { plugin: id, version: "0.1.0", permissions: {} as PluginGrant["permissions"], programPaths: {},
    programChecks: [], backend: "wasm", componentSha256: null, addedAt: 1, allowedTools: [], power: false };
}

function plugin(id: string, over: Partial<PluginView> = {}): PluginView {
  return {
    id, name: id.toUpperCase(), version: "0.1.0", description: "", added: grant(id), state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {}, ...over,
  };
}
const snapshot = (...plugins: PluginView[]): PluginsSnapshot => ({ plugins: Object.fromEntries(plugins.map((p) => [p.id, p])) });

describe("places and facts", () => {
  it("knows the core places' facts as the reader does, the New menu's none, and not a plugin's or a pane's item", () => {
    expect(coreFacts("start")).toEqual([]);
    expect(coreFacts("new-menu")).toEqual([]);
    expect(coreFacts("conversation/message")).toEqual(["conversation", "message", "role"]);
    expect(coreFacts("tab:files/title")).toEqual(["tab"]);
    expect(coreFacts("pane:git:changes/title")).toEqual(["pane"]);
    expect(coreFacts("pane:git:changes/item")).toBeNull();
    expect(coreFacts("files.tree-row")).toBeNull();
  });

  it("lists Papote's places, the New menu first, then each plugin's once, normalized, and keeps an own preset's places", () => {
    const files = plugin("files", { menus: [
      { id: "a", place: "files.tree-row", title: "A", handler: "a", priority: 0, danger: false },
      { id: "b", place: "files.tree-row", title: "B", handler: "b", priority: 0, danger: false },
      { id: "c", place: "pane:changes/item", title: "C", handler: "c", priority: 0, danger: false },
    ] as PluginView["menus"] });
    const places = placesOf(snapshot(files), [preset("wiki.update", { places: ["wiki.page", "wiki.other"] })], ["tab:gone/title", "start"]);
    expect(places.map((p) => p.place)).toEqual([
      "new-menu", "start", "conversation/message", "files.tree-row", "pane:files:changes/item", "wiki.page", "wiki.other", "tab:gone/title",
    ]);
    expect(places[0]).toMatchObject({ label: "New menu (＋ New ▾)", plugin: null, facts: [] });
    expect(places[3]?.plugin).toBe("FILES");
    expect(places[7]?.facts).toEqual(["tab"]);
  });

  it("never offers a conversation's own menu, which takes no preset, whoever names it", () => {
    const git = plugin("git", {
      menus: [
        { id: "see-diff", place: "conversation/item", title: "See diff", handler: "d", priority: 0, danger: false },
        { id: "blame", place: "files.tree-row", title: "Blame", handler: "b", priority: 0, danger: false },
      ] as PluginView["menus"],
      menuPlaces: [{ place: "conversation/item", context: ["conversation"] }],
    });
    const places = placesOf(snapshot(git), [preset("git.odd", { place: "conversation/item" })], ["conversation/item"]);
    expect(places.map((p) => p.place)).toEqual(["new-menu", "start", "conversation/message", "files.tree-row"]);
  });

  it("lists a plugin's menuPlaces with their context as the facts, and leaves a place no view lists unknown", () => {
    const files = plugin("files", { menuPlaces: [{ place: "files.editor-selection", context: ["path", "selection"] }] });
    expect(placesOf(snapshot(files), [], [])[3]).toMatchObject({ place: "files.editor-selection", plugin: "FILES", facts: ["path", "selection"] });
    expect(placesOf(snapshot(files), [], ["x.unlisted"])[4]?.facts).toBeNull();
  });

  it("reads a plugin preset's places as the shell opens them, an own one's as written", () => {
    expect(placesOfPreset(preset("git.x", { places: ["pane:changes/item", "tab:Git/title"] }))).toEqual(["pane:git:changes/item", "tab:git/title"]);
    expect(placesOfPreset(preset("own.1", { places: ["pane:x/title", "start"] }))).toEqual(["pane:x/title", "start"]);
  });
});

describe("the list", () => {
  const list = [
    preset("files.a"),
    preset("own.1", { places: ["start", "new-menu"] }),
    preset("wiki.b", { place: "wiki.page", hidden: true }),
    preset("files.c", { places: ["files.tree-row", "new-menu"] }),
  ];

  it("puts the person's own first, then each plugin's in the order listed", () => {
    expect(groupPresets(list).map((g) => [g.key, g.presets.map((p) => p.id)])).toEqual([
      ["own", ["own.1"]], ["files", ["files.a", "files.c"]], ["wiki", ["wiki.b"]],
    ]);
  });

  it("filters by any of a preset's places and by hidden, and counts a preset at each of its places", () => {
    expect(list.filter((p) => matchesFilter(p, { kind: "hidden" })).map((p) => p.id)).toEqual(["wiki.b"]);
    expect(list.filter((p) => matchesFilter(p, { kind: "place", place: "new-menu" })).map((p) => p.id)).toEqual(["own.1", "files.c"]);
    expect(list.filter((p) => matchesFilter(p, { kind: "all" }))).toHaveLength(4);
    expect(placeCounts(list)).toEqual([
      { place: "files.tree-row", count: 2 }, { place: "start", count: 1 }, { place: "new-menu", count: 2 }, { place: "wiki.page", count: 1 },
    ]);
    // A place named twice counts once.
    expect(placeCounts([preset("own.2", { places: ["start", "start"] })])).toEqual([{ place: "start", count: 1 }]);
  });

  it("lists a switch for each place with a preset, for a place whose switch is off, and always the New menu", () => {
    expect(wandPlaces(list, ["pane:git:changes/item", "start"])).toEqual(["files.tree-row", "start", "new-menu", "wiki.page", "pane:git:changes/item"]);
    // A message draws no wand: its presets are its right-click's, with no switch to show.
    const atMessage = [preset("own.9", { place: "conversation/message", places: ["conversation/message"] })];
    expect(wandPlaces(atMessage, ["conversation/message"])).toEqual(["new-menu"]);
    // The ▾ part of ＋ New shows with no preset at all: its switch is listed.
    expect(wandPlaces([], [])).toEqual(["new-menu"]);
    expect(wandPlaces([preset("own.2", { places: ["start"] })], [])).toEqual(["start", "new-menu"]);
  });
});

describe("the list's edits", () => {
  const inputs = [{ name: "ticket", type: "text" as const, required: true }];

  it("shows or hides a preset with its other fields as they are: places, inputs and syntax kept", () => {
    const p = preset("files.explain", { order: 1, inputs });
    expect(hiddenEdit(p, true)).toEqual({
      id: "files.explain", preset: { title: "explain", prompt: "Look at {{ fact.path }}", syntax: "jinja", inputs, hidden: true, order: 1 },
    });
    expect(hiddenEdit({ ...p, hidden: true }, false).preset.hidden).toBeUndefined();
    const own = hiddenEdit(preset("own.1", { places: ["start", "new-menu"], inputs, syntax: "legacy" }), true).preset;
    expect(own).toMatchObject({ places: ["start", "new-menu"], inputs, syntax: "legacy", hidden: true });
    expect(own).not.toHaveProperty("place");
  });

  it("copies a preset's lists, so a change of the edit never reaches the list", () => {
    const p = preset("own.3", { places: ["start"], inputs });
    const change = changeOf(p);
    change.places?.push("new-menu");
    change.inputs?.push({ name: "x", type: "bool" });
    expect(p.places).toEqual(["start"]);
    expect(p.inputs).toHaveLength(1);
  });

  it("switches a place's wand, or the New menu's ▾ part, off with a place row, on by removing it", () => {
    expect(wandEdit("start", false)).toEqual({ id: "place:start", preset: { wandHidden: true } });
    expect(wandEdit("new-menu", true)).toEqual({ id: "place:new-menu", preset: {} });
  });
});
