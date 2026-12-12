import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { PluginMark } from "@bindings/PluginMark";
import type { RemotePlugin } from "@bindings/RemotePlugin";
import { describe, expect, it } from "vitest";
import { pluginsCount } from "../src/state/pluginCountStrings";
import {
  MAX_QUERY,
  MAX_WORDS,
  categoriesOf,
  filterItems,
  fold,
  indexItems,
  initial,
  marketItems,
  matchScore,
  queryWords,
  withRemote,
  type MarketFilter,
  type MarketItem,
} from "../src/state/marketplace";

function plugin(id: string, over: Partial<PluginView> = {}): PluginView {
  return {
    id, name: id, version: "0.1.0", description: "", added: null, state: "idle", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {}, ...over,
  };
}
const snapshot = (...plugins: PluginView[]): PluginsSnapshot => ({ plugins: Object.fromEntries(plugins.map((p) => [p.id, p])) });

function item(id: string, over: Partial<MarketItem> = {}): MarketItem {
  return {
    id, name: id, description: "", version: "1.0.0", category: null, publisher: null, logo: null, keywords: [], source: "local", kind: "found", remote: null, added: false,
    state: "idle", error: null, refused: false, requiredBy: [], unusable: [], tab: null, ...over,
  };
}

const ALL: MarketFilter = { query: "", category: null, source: "all", sort: "relevance" };
const ITEMS = indexItems([
  item("git", { name: "Git", description: "Branches, diffs and commits.", category: "Developer tools", publisher: "Papote" }),
  item("github", { name: "GitHub", description: "Pull requests and issues.", category: "Connectors", publisher: "Papote" }),
  item("jira", { name: "Jira for Acme", description: "Links the issue keys in Git commits.", category: "Connectors", publisher: "Acme Platform team" }),
  item("chef", { name: "Chef agent", description: "Invents recipes (à la carte).", category: "Agents", publisher: "Léa Moreau" }),
  item("wiki", { name: "Wiki", description: "Linked pages [for] specs.*", category: "Writing", publisher: "Papote" }),
]);
const ids = (f: Partial<MarketFilter>) => filterItems(ITEMS, { ...ALL, ...f }).map((i) => i.id);

describe("marketItems", () => {
  it("makes a card per plugin, in id order, with its first tab and a refused manifest marked", () => {
    const items = marketItems(snapshot(
      plugin("zeta", { name: "Zeta", tabs: [{ id: "Board", title: "Board", view: "a.js" }, { id: "other", title: "O", view: "b.js" }] }),
      plugin("folder:broken", { name: "broken", state: "failed", error: "bad json", version: "" }),
      plugin("demo", { name: "Demo", description: "Dice", state: "running" }),
    ));
    expect(items.map((i) => i.id)).toEqual(["demo", "folder:broken", "zeta"]);
    expect(items[2]?.tab).toBe("board");
    expect(items[1]).toMatchObject({ refused: true, error: "bad json", tab: null });
    expect(items[0]).toMatchObject({ refused: false, category: null, publisher: null, source: "local", state: "running" });
  });

  it("carries the plugins that require it, and none from a server that sends none", () => {
    const old = plugin("old");
    Reflect.deleteProperty(old, "requiredBy");
    const items = marketItems(snapshot(plugin("dice-faces", { requiredBy: [{ id: "demo", name: "Demo" }] }), old));
    expect(items.find((i) => i.id === "dice-faces")?.requiredBy).toEqual([{ id: "demo", name: "Demo" }]);
    expect(items.find((i) => i.id === "old")?.requiredBy).toEqual([]);
  });

  it("is empty without a snapshot", () => {
    expect(marketItems(undefined)).toEqual([]);
  });
});

describe("withRemote icon", () => {
  const listed = (id: string, icon?: string): RemotePlugin => ({
    id, version: "1.0.0", published: null, security: false, papote: null, compatible: true, source: "main", offers: [],
    hasLogo: false, stale: false, localCopy: false, installed: null, name: id, description: null, category: null,
    publisher: null, keywords: [], ...(icon === undefined ? {} : { icon }),
  });

  it("gives a plugin only a source lists the icon the source sends", () => {
    const items = withRemote([], [listed("remote-only", "rocket"), listed("no-icon")]);
    expect(items.find((i) => i.id === "remote-only")).toMatchObject({ kind: "remote", icon: "rocket" });
    expect(items.find((i) => i.id === "no-icon")?.icon).toBeUndefined();
  });

  it("keeps an installed plugin's own icon over the listed one, and fills a missing one", () => {
    const found = marketItems(snapshot(plugin("own", { icon: "star" }), plugin("bare")));
    const items = withRemote(found, [listed("own", "rocket"), listed("bare", "rocket")]);
    expect(items.find((i) => i.id === "own")?.icon).toBe("star");
    expect(items.find((i) => i.id === "bare")?.icon).toBe("rocket");
  });
});

describe("withRemote mark", () => {
  const mark: PluginMark = { colouring: "fig", pieces: [{ tone: "ink", points: [[0, 0], [16, 0], [8, 8]] }] };
  const listed = (id: string, withMark: boolean): RemotePlugin => ({
    id, version: "1.0.0", published: null, security: false, papote: null, compatible: true, source: "main", offers: [],
    hasLogo: false, stale: false, localCopy: false, installed: null, name: id, description: null, category: null,
    publisher: null, keywords: [], ...(withMark ? { mark } : {}),
  });

  it("gives a plugin only a source lists the mark the source sends", () => {
    const items = withRemote([], [listed("with", true), listed("without", false)]);
    expect(items.find((i) => i.id === "with")?.mark).toEqual(mark);
    expect(items.find((i) => i.id === "without")?.mark).toBeUndefined();
  });
});

describe("search", () => {
  it("lists everything by name with no query", () => {
    expect(ids({})).toEqual(["chef", "git", "github", "jira", "wiki"]);
    expect(ids({ query: "   \t\n " })).toEqual(["chef", "git", "github", "jira", "wiki"]);
  });

  it("matches name, description, category and publisher, the name first", () => {
    expect(ids({ query: "git" })).toEqual(["git", "github", "jira"]);
    expect(ids({ query: "connectors" })).toEqual(["github", "jira"]);
    expect(ids({ query: "acme platform" })).toEqual(["jira"]);
    expect(ids({ query: "recipes" })).toEqual(["chef"]);
  });

  it("ignores case and accents, both ways", () => {
    expect(ids({ query: "GIT" })).toEqual(ids({ query: "git" }));
    expect(ids({ query: "lea" })).toEqual(["chef"]);
    expect(ids({ query: "LÉA" })).toEqual(["chef"]);
    expect(ids({ query: "a la carte" })).toEqual(["chef"]);
    // Composed and decomposed é are the same letter.
    expect(ids({ query: "léa" })).toEqual(["chef"]);
  });

  it("needs every word", () => {
    expect(ids({ query: "kanban board" })).toEqual([]);
    expect(ids({ query: "git commits" })).toEqual(["git", "jira"]);
  });

  it("reads regex characters as text", () => {
    expect(ids({ query: ".*" })).toEqual(["wiki"]);
    expect(ids({ query: "[for]" })).toEqual(["wiki"]);
    expect(ids({ query: "(" })).toEqual(["chef"]);
    for (const q of ["\\", "^$", "a|b", "+?", "(?<x>", "\\p{L}", "[", "*"]) {
      expect(() => ids({ query: q })).not.toThrow();
    }
    expect(ids({ query: "+?" })).toEqual([]);
  });

  it("cuts a very long query and its words", () => {
    const long = "git ".repeat(10_000);
    expect(queryWords(long)).toEqual(["git"]);
    expect(ids({ query: long })).toEqual(["git", "github", "jira"]);
    expect(queryWords("x".repeat(MAX_QUERY * 5))[0]).toHaveLength(MAX_QUERY);
    const many = Array.from({ length: 50 }, (_, i) => `w${i}`).join(" ");
    expect(queryWords(many)).toHaveLength(MAX_WORDS);
    expect(ids({ query: "y".repeat(100_000) })).toEqual([]);
  });

  it("ranks a name start above a description hit", () => {
    const [git, jira] = [ITEMS[0], ITEMS[2]];
    if (!git || !jira) throw new Error("fixture");
    expect(matchScore(git, ["git"])).toBeGreaterThan(matchScore(jira, ["git"]) ?? 0);
    expect(matchScore(git, ["nothing"])).toBeNull();
  });

  it("sorts by name when asked, whatever the score", () => {
    expect(ids({ query: "git", sort: "name" })).toEqual(["git", "github", "jira"]);
    expect(ids({ query: "papote", sort: "name" })).toEqual(["git", "github", "wiki"]);
  });
});

describe("category and source", () => {
  it("keeps one category, ignoring case and accents", () => {
    expect(ids({ category: "Connectors" })).toEqual(["github", "jira"]);
    expect(ids({ category: "connectors", query: "jira" })).toEqual(["jira"]);
    expect(ids({ category: "Nope" })).toEqual([]);
  });

  it("keeps one source", () => {
    expect(ids({ source: "local" })).toHaveLength(5);
  });

  it("lists the categories present once each, by name", () => {
    expect(categoriesOf([
      item("a", { category: "Writing" }), item("b", { category: "writing" }), item("c", { category: "  " }),
      item("d", { category: null }), item("e", { category: "Agents" }), item("f", { category: "Écriture" }),
    ])).toEqual(["Agents", "Écriture", "Writing"]);
    expect(categoriesOf([item("a")])).toEqual([]);
  });
});

describe("text", () => {
  it("folds", () => {
    expect(fold("  Écrire  VITE\n")).toBe("ecrire vite");
    expect(fold("")).toBe("");
  });

  it("takes a logo letter whole", () => {
    expect(initial("  git")).toBe("G");
    expect(initial("écrire")).toBe("É");
    expect(initial("👩‍💻 dev")).toBe("👩‍💻");
    expect(initial("   ")).toBe("?");
  });

  it("counts", () => {
    // 0 is left out: the plural form follows the system locale (`pluralForm`), and French counts 0 as "one".
    expect(pluginsCount(1)).toBe("1 plugin");
    expect(pluginsCount(12)).toBe("12 plugins");
  });
});
