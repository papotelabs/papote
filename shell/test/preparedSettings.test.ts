import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { PluginGrant } from "@bindings/PluginGrant";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import { describe, expect, it } from "vitest";
import {
  checkForm, choiceOf, coreFacts, editOf, formOf, groupPresets, hiddenEdit, matchesFilter, placeCounts, placesOf,
  sampleFacts, wandEdit, wandPlaces, withProvider, type PresetForm,
} from "../src/state/preparedSettings";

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

function preset(id: string, over: Partial<PreparedPreset> = {}): PreparedPreset {
  const [owner = "own"] = id.split(".");
  return { id, plugin: owner, place: "files.tree-row", title: id, prompt: "Look at {path}", priority: 0, hidden: false, edited: false, missing: [], ...over };
}

const options: ChoiceOptions = {
  agents: [{ name: "assistant", label: "Assistant" }, { name: "reviewer", label: "Reviewer" }] as ChoiceOptions["agents"],
  providers: [{ id: "anthropic", label: "Anthropic", models: [{ id: "opus", label: "Opus" }, { id: "haiku", label: "Haiku" }] }] as unknown as ChoiceOptions["providers"],
};

const form = (over: Partial<PresetForm> = {}): PresetForm => ({ ...formOf(null), title: "Mine", prompt: "Plan {workspace}", ...over });

describe("places and facts", () => {
  it("knows the core places' facts as the reader does, and not a plugin's or a pane's item", () => {
    expect(coreFacts("start")).toEqual([]);
    expect(coreFacts("conversation/message")).toEqual(["conversation", "message", "role"]);
    expect(coreFacts("tab:files/title")).toEqual(["tab"]);
    expect(coreFacts("pane:git:changes/title")).toEqual(["pane"]);
    expect(coreFacts("pane:git:changes/item")).toBeNull();
    expect(coreFacts("files.tree-row")).toBeNull();
  });

  it("lists Papote's places, then each plugin's menu places once, normalized, and keeps an own preset's place", () => {
    const files = plugin("files", { menus: [
      { id: "a", place: "files.tree-row", title: "A", handler: "a", priority: 0, danger: false },
      { id: "b", place: "files.tree-row", title: "B", handler: "b", priority: 0, danger: false },
      { id: "c", place: "pane:changes/item", title: "C", handler: "c", priority: 0, danger: false },
    ] as PluginView["menus"] });
    const places = placesOf(snapshot(files), [preset("wiki.update", { place: "wiki.page" })], "tab:gone/title");
    expect(places.map((p) => p.place)).toEqual(["start", "conversation/message", "files.tree-row", "pane:files:changes/item", "wiki.page", "tab:gone/title"]);
    expect(places[2]?.plugin).toBe("FILES");
    expect(places[5]?.facts).toEqual(["tab"]);
  });

  it("never offers a conversation's own menu, which takes no preset, whoever names it", () => {
    const git = plugin("git", {
      menus: [
        { id: "see-diff", place: "conversation/item", title: "See diff", handler: "d", priority: 0, danger: false },
        { id: "blame", place: "files.tree-row", title: "Blame", handler: "b", priority: 0, danger: false },
      ] as PluginView["menus"],
      menuPlaces: [{ place: "conversation/item", context: ["conversation"] }],
    });
    const places = placesOf(snapshot(git), [preset("git.odd", { place: "conversation/item" })], "conversation/item");
    expect(places.map((p) => p.place)).toEqual(["start", "conversation/message", "files.tree-row"]);
    // Its facts are known all the same, as the backend's reader knows them.
    expect(coreFacts("conversation/item")).toEqual(["conversation", "title", "workPlace", "folder"]);
  });

  it("lists a plugin's menuPlaces with their context as the facts, and leaves a place no view lists unknown", () => {
    const files = plugin("files", { menuPlaces: [{ place: "files.editor-selection", context: ["path", "selection"] }] });
    const places = placesOf(snapshot(files), [], null);
    expect(places.map((p) => p.place)).toEqual(["start", "conversation/message", "files.editor-selection"]);
    expect(places[2]).toMatchObject({ plugin: "FILES", facts: ["path", "selection"] });
    expect(checkForm(form({ prompt: "{path} {selection} {workspace}" }), { facts: places[2]?.facts ?? null, options: null, initial: form() })).toEqual({});
    expect(checkForm(form({ prompt: "{nope}" }), { facts: places[2]?.facts ?? null, options: null, initial: form() }).prompt).toBeDefined();
    expect(placesOf(snapshot(files), [], "x.unlisted")[3]?.facts).toBeNull();
  });
});

describe("the list", () => {
  const list = [preset("files.a"), preset("own.1", { place: "start" }), preset("wiki.b", { place: "wiki.page", hidden: true }), preset("files.c")];

  it("puts the person's own first, then each plugin's in the order listed", () => {
    expect(groupPresets(list).map((g) => [g.key, g.presets.map((p) => p.id)])).toEqual([
      ["own", ["own.1"]], ["files", ["files.a", "files.c"]], ["wiki", ["wiki.b"]],
    ]);
  });

  it("filters by place and by hidden, and counts each place", () => {
    expect(list.filter((p) => matchesFilter(p, { kind: "hidden" })).map((p) => p.id)).toEqual(["wiki.b"]);
    expect(list.filter((p) => matchesFilter(p, { kind: "place", place: "start" })).map((p) => p.id)).toEqual(["own.1"]);
    expect(placeCounts(list)).toEqual([{ place: "files.tree-row", count: 2 }, { place: "start", count: 1 }, { place: "wiki.page", count: 1 }]);
  });

  it("lists a wand switch for each place with a preset, and for a hidden wand's place", () => {
    expect(wandPlaces(list, ["pane:git:changes/item", "start"])).toEqual(["files.tree-row", "start", "wiki.page", "pane:git:changes/item"]);
  });
});

describe("the editor's checks", () => {
  const initial = form();
  const ctx = { facts: [] as string[] | null, options, initial };

  it("refuses an empty or long title, a malformed brace, an unknown placeholder at a place whose facts are known", () => {
    expect(checkForm(form({ title: "  " }), ctx).title).toBeDefined();
    expect(checkForm(form({ title: "x".repeat(121) }), ctx).title).toBeDefined();
    expect(checkForm(form({ prompt: "Look at {path" }), ctx).prompt).toBeDefined();
    expect(checkForm(form({ prompt: "Look at {path}" }), ctx).prompt).toContain("{path}");
    expect(checkForm(form({ prompt: "{{literal}} in {workspace} by {plugin}" }), ctx)).toEqual({});
  });

  it("does not check placeholders when the place's facts are unknown", () => {
    expect(checkForm(form({ prompt: "Look at {path}" }), { ...ctx, facts: null })).toEqual({});
  });

  it("refuses an agent, provider or model the workspace lacks, unless kept as saved", () => {
    expect(checkForm(form({ agent: "ghost" }), ctx).agent).toBeDefined();
    expect(checkForm(form({ provider: "openai" }), ctx).provider).toBeDefined();
    expect(checkForm(form({ provider: "anthropic", model: "gpt" }), ctx).model).toBeDefined();
    expect(checkForm(form({ agent: "ghost" }), { ...ctx, initial: form({ agent: "ghost" }) })).toEqual({});
    expect(checkForm(form({ agent: "ghost" }), { ...ctx, options: null })).toEqual({});
  });

  it("drops the model when the new provider does not offer it", () => {
    expect(withProvider(form({ provider: "anthropic", model: "opus" }), "", options).model).toBe("");
    expect(withProvider(form({ provider: "x", model: "opus" }), "anthropic", options).model).toBe("opus");
  });

  it("builds the setup from the fields set; a model only with its provider", () => {
    expect(choiceOf(form())).toEqual({});
    expect(choiceOf(form({ agent: "reviewer", model: "opus", effort: "high" }))).toEqual({ agent: "reviewer", effort: "high" });
    expect(choiceOf(form({ provider: "anthropic", model: "opus" }))).toEqual({ provider: "anthropic", model: "opus" });
  });

  it("fills the preview's facts: the workspace and source as they are, others as ‹name›", () => {
    expect(sampleFacts("{path} in {workspace}", "dev", "own")).toEqual({ workspace: "dev", plugin: "own", path: "‹path›" });
  });
});

describe("the edits", () => {
  it("adds a new own preset whole, without id, the wand icon left out", () => {
    expect(editOf(null, form({ place: "start", agent: "reviewer" }))).toEqual({
      preset: { title: "Mine", prompt: "Plan {workspace}", place: "start", choice: { agent: "reviewer" } },
    });
  });

  it("replaces an own preset whole, keeping hidden and order", () => {
    const own = preset("own.2", { place: "start", hidden: true, order: 3, choice: { agent: "reviewer" } });
    expect(editOf(own, { ...formOf(own), title: "Renamed", agent: "" })).toEqual({
      id: "own.2", preset: { title: "Renamed", prompt: "Look at {path}", place: "start", hidden: true, order: 3, choice: {} },
    });
  });

  it("sends a plugin preset's every field, never its place; a setup with nothing set left out when it had none", () => {
    const shipped = preset("files.explain", { icon: "search" });
    expect(editOf(shipped, { ...formOf(shipped), prompt: "Explain {path}" })).toEqual({
      id: "files.explain", preset: { title: "files.explain", prompt: "Explain {path}", icon: "search" },
    });
  });

  it("shows or hides a preset with its other fields as they are", () => {
    const p = preset("files.explain", { order: 1 });
    expect(hiddenEdit(p, true)).toEqual({ id: "files.explain", preset: { title: "files.explain", prompt: "Look at {path}", hidden: true, order: 1 } });
    expect(hiddenEdit({ ...p, hidden: true }, false).preset.hidden).toBeUndefined();
    expect(hiddenEdit(preset("own.1"), true).preset.place).toBe("files.tree-row");
  });

  it("switches a place's wand off with a place row, on by removing it", () => {
    expect(wandEdit("start", false)).toEqual({ id: "place:start", preset: { wandHidden: true } });
    expect(wandEdit("start", true)).toEqual({ id: "place:start", preset: {} });
  });
});
