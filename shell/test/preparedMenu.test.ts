import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import { describe, expect, it } from "vitest";
import { menuBlocks } from "../src/plugins/contributions";
import { menuSections, neededAt, needsOf, placesOfPreset, pluginsKey, presetsAt, rawPlaceOf, setupSummary, wandDetail } from "../src/state/preparedMenu";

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

function preset(id: string, over: Partial<PreparedPreset> = {}): PreparedPreset {
  const [owner = "own", entry = id] = id.split(".");
  // `place` in `over` stands for a list of one, as the wire's `place` is the first of `places`.
  const places = over.places ?? [over.place ?? "files.tree-row"];
  return {
    id, plugin: owner, title: entry, prompt: "Look at {path}", syntax: "legacy", inputs: [], needsDialog: false, needs: [],
    priority: 0, hidden: false, edited: false, missing: [], ...over, place: places[0] ?? "", places,
  };
}

const files = plugin("files", 1, {
  menus: [
    { id: "copy", place: "files.tree-row", title: "Copy path", handler: "copy", priority: 0, danger: false },
    { id: "explain", place: "files.tree-row", title: "Explain", prepared: { prompt: "Explain {path}" }, priority: 0, danger: false },
  ],
});
const wiki = plugin("wiki", 2);
const at = { workspace: "dev", place: "files.tree-row", context: { path: "a.rs" }, file: null };

describe("presetsAt", () => {
  it("keeps the visible presets of the place whose plugin runs, the person's own included", () => {
    const list = [
      preset("files.explain"),
      preset("files.hidden", { hidden: true }),
      preset("files.elsewhere", { place: "files.editor-tab" }),
      preset("gone.one"),
      preset("own.1"),
    ];
    const items = presetsAt(list, snapshot(files), at);
    expect(items.map((i) => i.id)).toEqual(["prepared.files.explain", "prepared.own.1"]);
    expect(items[0]?.plugin?.id).toBe("files");
    expect(items[1]?.plugin).toBeNull();
    expect(items[0]?.icon).toBe("wand");
  });

  it("leaves out a failed plugin's and those whose when does not hold", () => {
    const failed = plugin("wiki", 2, { state: "failed" });
    const list = [preset("wiki.page"), preset("files.rs", { when: { context: { path: "**/*.rs" } } }), preset("files.md", { when: { context: { path: "**/*.md" } } })];
    expect(presetsAt(list, snapshot(files, failed), at).map((i) => i.id)).toEqual(["prepared.files.rs"]);
  });

  it("matches a bare pane place as its plugin's own", () => {
    const list = [preset("files.p", { place: "pane:explorer/title" })];
    expect(presetsAt(list, snapshot(files), { ...at, place: "pane:files:explorer/title" })).toHaveLength(1);
  });

  it("orders by the person's order first, then group as first listed, then priority", () => {
    const list = [
      preset("files.a", { group: "x", priority: 0 }),
      preset("files.b", { group: "y", priority: 9 }),
      preset("files.c", { group: "x", priority: 5 }),
      preset("files.d", { order: 2 }),
      preset("files.e", { order: 1 }),
    ];
    expect(presetsAt(list, snapshot(files), at).map((i) => i.preset.id)).toEqual(["files.e", "files.d", "files.c", "files.a", "files.b"]);
  });

  it("marks the facts the core says the place lacks", () => {
    const list = [preset("files.a", { needs: [{ place: "files.tree-row", facts: ["lines", "from"] }, { place: "files.editor-tab", facts: ["path"] }] })];
    const [item] = presetsAt(list, snapshot(files), at);
    expect(item?.missing).toEqual(["lines", "from"]);
    expect(item && needsOf(item)).toBe("needs lines, from");
  });

  it("offers a preset at each of its places, remembering the place as it lists it and the open file", () => {
    const list = [preset("files.multi", { places: ["files.tree-row", "pane:explorer/title", "new-menu"] })];
    const [item] = presetsAt(list, snapshot(files), { ...at, place: "pane:files:explorer/title", file: "a.rs" });
    expect(item).toMatchObject({ place: "pane:files:explorer/title", rawPlace: "pane:explorer/title", file: "a.rs" });
    expect(presetsAt(list, snapshot(files), { ...at, place: "new-menu" })).toHaveLength(1);
    expect(presetsAt(list, snapshot(files), { ...at, place: "start" })).toEqual([]);
  });

  it("lists the places as the shell opens them, and finds the raw one", () => {
    const p = preset("files.p", { places: ["pane:explorer/title", "tab:Files/title"] });
    expect(placesOfPreset(p)).toEqual(["pane:files:explorer/title", "tab:files/title"]);
    expect(rawPlaceOf(p, "tab:files/title")).toBe("tab:Files/title");
    expect(rawPlaceOf(p, "start")).toBeUndefined();
    expect(placesOfPreset(preset("own.1", { places: ["pane:x/title"] }))).toEqual(["pane:x/title"]);
    expect(neededAt(p, "none")).toEqual([]);
  });

  it("is empty without a list", () => {
    expect(presetsAt(undefined, snapshot(files), at)).toEqual([]);
  });
});

describe("the wand's list", () => {
  it("says the setup as set", () => {
    expect(setupSummary(undefined)).toBe("");
    expect(setupSummary({ agent: "wiki.writer", model: "m1", effort: "medium" })).toBe("wiki.writer · m1 · medium effort");
    expect(setupSummary({ effort: null })).toBe("");
  });

  it("gives what is missing, else where it is from and its setup", () => {
    const [ok, lacking, own] = presetsAt(
      [preset("files.a", { choice: { effort: "high" } }), preset("own.1"), preset("files.b", { needs: [{ place: "files.tree-row", facts: ["selection"] }] })],
      snapshot(files),
      at,
    );
    expect(ok && wandDetail(ok)).toBe("FILES · high effort");
    expect(own && wandDetail(own)).toBe("you");
    expect(lacking && wandDetail(lacking)).toBe("needs selection");
  });
});

describe("menuSections", () => {
  it("puts presets after their plugin's items, a block of their own when it lends nothing else, the person's last", () => {
    const snap = snapshot(files, wiki);
    const blocks = menuBlocks(snap, "files.tree-row", at.context, null, "files");
    // The manifest's preset entry is not an ordinary item: it comes through prepared.list.
    expect(blocks[0]?.groups.flat().map((i) => i.entry.id)).toEqual(["copy"]);
    const items = presetsAt([preset("own.1"), preset("wiki.w"), preset("files.explain")], snap, at);
    const sections = menuSections(blocks, items, "files");
    expect(sections.map((s) => [s.key, s.groups.length, s.presets.map((p) => p.id)])).toEqual([
      ["files", 1, ["prepared.files.explain"]],
      ["wiki", 0, ["prepared.wiki.w"]],
      ["own", 0, ["prepared.own.1"]],
    ]);
    expect(sections[2]?.name).toBe("Papote");
  });

  it("puts the owner's presets-only block first", () => {
    const snap = snapshot(files, wiki);
    const items = presetsAt([preset("wiki.w")], snap, at);
    const sections = menuSections(menuBlocks(snap, "files.tree-row", {}, null, "wiki"), items, "wiki");
    expect(sections.map((s) => s.key)).toEqual(["wiki", "files"]);
  });
});

describe("pluginsKey", () => {
  it("changes with a plugin's version, state or grant, not with a new object", () => {
    const a = pluginsKey(snapshot(files));
    expect(pluginsKey(snapshot({ ...files }))).toBe(a);
    expect(pluginsKey(snapshot({ ...files, version: "0.2.0" }))).not.toBe(a);
    expect(pluginsKey(snapshot({ ...files, state: "failed" }))).not.toBe(a);
    expect(pluginsKey(snapshot({ ...files, added: null }))).not.toBe(a);
    expect(pluginsKey(undefined)).toBe("");
  });
});
