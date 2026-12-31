import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { describe, expect, it } from "vitest";
import { menuBlocks } from "../src/plugins/contributions";
import { corePlace, menuSections, needsOf, newMenuDetail, placesOfPreset, pluginsKey, presetsAt, setupSummary, startsHow, wandDetail } from "../src/state/preparedMenu";
import { presetFixture as preset, usesFixture } from "./preparedFixtures";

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

  it("marks the facts the template uses that the place lacks; workspace and plugin are always there", () => {
    const list = [preset("files.a", { uses: usesFixture({ fact: ["from", "lines", "path", "plugin", "workspace"], papote: ["branch"] }) })];
    const [item] = presetsAt(list, snapshot(files), at);
    expect(item?.missing).toEqual(["from", "lines"]);
    expect(item && needsOf(item)).toBe("needs from, lines");
  });

  it("reads the facts from `uses`, never from the template's text", () => {
    const [item] = presetsAt([preset("files.a", { prompt: "{{ fact.lines }}", uses: usesFixture() })], snapshot(files), at);
    expect(item?.missing).toEqual([]);
  });

  it("names the place the core holds: the preset's own entry whose shell form is the place opened", () => {
    const p = preset("files.p", { places: ["pane:explorer/item", "files.tree-row"] });
    expect(corePlace(p, "pane:files:explorer/item")).toBe("pane:explorer/item");
    expect(corePlace(p, "files.tree-row")).toBe("files.tree-row");
    expect(corePlace(p, "elsewhere")).toBe("elsewhere");
    expect(corePlace({ plugin: "own", place: "start", places: [] }, "start")).toBe("start");
  });

  it("offers a preset at each of its places", () => {
    const list = [preset("own.1", { places: ["files.tree-row", "new-menu"] }), preset("files.b", { places: ["pane:explorer/title", "files.tree-row"] })];
    expect(presetsAt(list, snapshot(files), at).map((i) => i.id)).toEqual(["prepared.own.1", "prepared.files.b"]);
    expect(presetsAt(list, snapshot(files), { ...at, place: "new-menu" }).map((i) => i.id)).toEqual(["prepared.own.1"]);
    expect(placesOfPreset(list[1] ?? preset("x"))).toEqual(["pane:files:explorer/title", "files.tree-row"]);
    expect(placesOfPreset({ plugin: "own", place: "start", places: [] })).toEqual(["start"]);
  });

  it("is empty without a list", () => {
    expect(presetsAt(undefined, snapshot(files), at)).toEqual([]);
  });
});

describe("the New menu's list", () => {
  const input = (name: string) => ({ name, type: "text" as const });

  it("says how a preset starts: the composer, the inputs it asks, or a preview of env values", () => {
    expect(startsHow(preset("own.1"))).toBe("opens in the composer");
    expect(startsHow(preset("own.1", { inputs: [input("a")] }))).toBe("asks 1 thing");
    expect(startsHow(preset("own.1", { inputs: [input("a"), input("b"), input("c")] }))).toBe("asks 3 things");
    expect(startsHow(preset("own.1", { needsDialog: true, uses: usesFixture({ env: ["GITHUB_USER"] }) }))).toBe("shows the message first");
  });

  it("puts the setup before it, and what is lacking in place of both", () => {
    const newMenu = { ...at, place: "new-menu", context: {} };
    const [ok, lacking] = presetsAt(
      [preset("own.1", { places: ["new-menu"], choice: { agent: "claude" }, inputs: [input("t")], uses: usesFixture({ input: ["t"] }) }), preset("own.2", { places: ["new-menu"] })],
      snapshot(files),
      newMenu,
    );
    expect(ok && newMenuDetail(ok)).toBe("claude · asks 1 thing");
    expect(lacking && newMenuDetail(lacking)).toBe("needs path");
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
      [preset("files.a", { choice: { effort: "high" } }), preset("own.1"), preset("files.b", { uses: usesFixture({ fact: ["selection"] }) })],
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
