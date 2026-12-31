// Settings' search (state/settingsSearch.ts): the cards read from the core's places table, the
// entries the side list shows, and which of them a typed text finds: by a category's or a page's
// label, by a card's title or description, never a page the list hides.

import { describe, expect, it } from "vitest";
import placesText from "../../crates/papote-core/src/places.json?raw";
import { ACCOUNTS_PAGE, MCP_PAGE, SETTINGS_PAGE_IDS, type SettingsCategoryId, type SettingsPageId } from "../src/state/settingsCategories";
import { hitsByCategory, placeCards, searchEntries, searchSettings, searchWords, type SearchCard, type SearchHit } from "../src/state/settingsSearch";
import { settingsSearchEntries } from "../src/ui/settings/settingsSearchIndex";

const labels = { category: (id: SettingsCategoryId) => `C-${id}`, page: (id: SettingsPageId) => `P-${id.split("/")[1] ?? ""}` };
const card = (title: string, description = "", anchor: string | null = null): SearchCard => ({ title, description, anchor });
const CARDS = new Map<SettingsPageId, SearchCard[]>([
  ["workspace/limits", [card("Per-turn cap", "Stops a runaway turn early.", "per-turn-cap"), card("Command limits", "Its run timeout.", "command-settings")]],
  ["papote/appearance", [card("Theme", "Papote's colour theme.", "appearance-theme"), card("Panel motion", "How panels move.", "appearance-motion")]],
  [MCP_PAGE, [card("MCP servers", "The links to outside MCP servers.")]],
]);
const entries = (mcpServers = false, plugins: { id: string; name: string }[] = [], connectedAccounts = false) =>
  searchEntries({ mcpServers, connectedAccounts }, labels, CARDS, plugins);
const found = (hits: SearchHit[] | null) => (hits ?? []).map((h) => h.entry.page ?? `plugin:${h.entry.plugin ?? ""}`);

describe("searchWords", () => {
  it("folds case and accents, and splits on what is not a letter or a digit", () => {
    expect(searchWords("  Per-Turn  CAP ")).toEqual(["per", "turn", "cap"]);
    expect(searchWords("Débit 2")).toEqual(["debit", "2"]);
    expect(searchWords("  ")).toEqual([]);
    expect(searchWords("&›")).toEqual([]);
  });
});

describe("placeCards", () => {
  const cards = placeCards(JSON.parse(placesText));

  it("files each Settings place of the core's table under its sub-page, with its anchor", () => {
    expect(cards.get("workspace/limits")?.map((c) => c.title)).toEqual(["Per-turn cap", "Idle stop", "Activity retention", "Command limits", "Claude Code settings"]);
    expect(cards.get("workspace/limits")?.[0]).toMatchObject({ anchor: "per-turn-cap" });
    expect(cards.get("workspace/limits")?.[0]?.description).toContain("runaway turn");
    // A page under a sub-page is that sub-page's; one with no anchor has none.
    expect(cards.get("plugins/marketplace")?.map((c) => c.title)).toContain("Install a plugin from a folder or a zip");
    expect(cards.get("workspace/prepared-conversations")).toEqual([expect.objectContaining({ title: "Prepared conversations", anchor: null })]);
  });

  it("keeps only places of pages the tree has", () => {
    for (const page of cards.keys()) expect(SETTINGS_PAGE_IDS).toContain(page);
    const titles = [...cards.values()].flat().map((c) => c.title);
    expect(titles).not.toContain("Notifications bell");
    expect(titles).not.toContain("Home prompt");
  });

  it("reads nothing from what is not a table of places", () => {
    expect(placeCards(null).size).toBe(0);
    expect(placeCards({ route: "/settings/papote/general", title: "x" }).size).toBe(0);
    expect(placeCards([null, 3, "x", { route: 4, title: "x" }, { route: "/settings/papote/general" }, { route: "/settings/nope/general", title: "x" }, { route: "/w/dev", title: "x" }]).size).toBe(0);
    expect(placeCards([{ route: "/settings/papote/general?ws={ws}", title: "Logs", description: 4 }]).get("papote/general")).toEqual([{ title: "Logs", description: "", anchor: null }]);
  });
});

describe("searchEntries", () => {
  it("lists the sub-pages the side list shows, in its order, each with its labels and cards", () => {
    const all = entries();
    expect(all.map((e) => e.page)).toEqual(SETTINGS_PAGE_IDS.filter((p) => p !== MCP_PAGE && p !== ACCOUNTS_PAGE));
    const limits = all.find((e) => e.page === "workspace/limits");
    expect(limits).toMatchObject({ category: "workspace", categoryLabel: "C-workspace", label: "P-limits", plugin: null });
    expect(limits?.cards).toHaveLength(2);
    expect(all.find((e) => e.page === "workspace/folder")?.cards).toEqual([]);
  });

  it("leaves MCP servers out while its flag is off", () => {
    expect(entries(false).some((e) => e.page === MCP_PAGE)).toBe(false);
    expect(entries(true, [], true).map((e) => e.page)).toEqual(SETTINGS_PAGE_IDS);
  });

  it("leaves Connected accounts out while its flag is off", () => {
    expect(entries(true).some((e) => e.page === ACCOUNTS_PAGE)).toBe(false);
    expect(entries(false, [], true).map((e) => e.page)).toContain(ACCOUNTS_PAGE);
  });

  it("lists the plugins added to the workspace under Plugins, after the Marketplace", () => {
    const plugins = entries(false, [{ id: "git", name: "Git" }]).filter((e) => e.category === "plugins");
    expect(plugins.map((e) => [e.page, e.plugin, e.label])).toEqual([["plugins/marketplace", null, "P-marketplace"], [null, "git", "Git"]]);
  });
});

describe("searchSettings", () => {
  it("searches nothing for a blank text", () => {
    expect(searchSettings("", entries())).toBeNull();
    expect(searchSettings("  - ", entries())).toBeNull();
  });

  it("finds a sub-page by its label, whatever the case", () => {
    const hits = searchSettings("p-LIMITS", entries());
    expect(found(hits)).toEqual(["workspace/limits"]);
    expect(hits?.[0]?.card).toBeNull();
  });

  it("finds every sub-page of a category by the category's label", () => {
    expect(found(searchSettings("c-security", entries()))).toEqual(["security/secrets"]);
    // A category's label and a page's, together.
    expect(found(searchSettings("c-security secrets", entries()))).toEqual(["security/secrets"]);
  });

  it("finds a sub-page by a card's title or description, and says which card", () => {
    const byTitle = searchSettings("theme", entries());
    expect(found(byTitle)).toEqual(["papote/appearance"]);
    expect(byTitle?.[0]?.card).toMatchObject({ title: "Theme", anchor: "appearance-theme" });
    const byDescription = searchSettings("timeout", entries());
    expect(found(byDescription)).toEqual(["workspace/limits"]);
    expect(byDescription?.[0]?.card?.title).toBe("Command limits");
    // A page's label and one of its cards', together.
    expect(searchSettings("limits runaway", entries())?.[0]?.card?.title).toBe("Per-turn cap");
  });

  it("matches every word, never across two cards", () => {
    expect(searchSettings("theme motion", entries())).toEqual([]);
    expect(searchSettings("theme zzz", entries())).toEqual([]);
    expect(found(searchSettings("panel move", entries()))).toEqual(["papote/appearance"]);
  });

  it("answers an empty list when nothing matches", () => {
    expect(searchSettings("zzz", entries())).toEqual([]);
  });

  it("never finds a hidden page: MCP servers only while its flag is on", () => {
    expect(found(searchSettings("mcp", entries(false)))).toEqual([]);
    expect(found(searchSettings("outside", entries(false)))).toEqual([]);
    expect(found(searchSettings("mcp", entries(true)))).toEqual([MCP_PAGE]);
  });

  it("finds a plugin's own page by the plugin's name", () => {
    expect(found(searchSettings("git", entries(false, [{ id: "git", name: "Git" }])))).toEqual(["plugin:git"]);
  });
});

describe("hitsByCategory", () => {
  it("groups the hits under their categories, in order", () => {
    const groups = hitsByCategory(searchSettings("limits", entries()) ?? []);
    expect(groups.map((g) => [g.category, g.label, found(g.hits)])).toEqual([["workspace", "C-workspace", ["workspace/limits"]]]);
    const two = hitsByCategory(searchSettings("p", entries()) ?? []);
    expect(two.map((g) => g.category)).toEqual(["papote", "workspace", "agents", "security", "plugins", "experimental"]);
    expect(hitsByCategory([])).toEqual([]);
  });
});

describe("the shell's own index", () => {
  it("finds the pages by the shell's labels, the core's places and the pages' leads", () => {
    const real = (query: string, mcp = false) => found(searchSettings(query, settingsSearchEntries({ mcpServers: mcp, connectedAccounts: false }, [])));
    expect(real("agent defaults")).toEqual(["agents/agent-defaults"]);
    expect(real("agents & models")).toEqual(["agents/providers", "agents/model-tiers", "agents/agent-defaults", "agents/approval-levels", "agents/risk-sizes"]);
    // Approval levels and Risk sizes moved from Security to Agents: their names still find them there.
    expect(real("approval levels")).toContain("agents/approval-levels");
    expect(real("risk sizes")).toContain("agents/risk-sizes");
    expect(real("idle stop")).toEqual(["workspace/limits"]);
    expect(real("do not disturb")).toEqual(["papote/notifications"]);
    // A lead: General says where new workspaces go.
    expect(real("new workspaces")).toContain("papote/general");
    expect(real("zzzz")).toEqual([]);
  });

  it("finds a setting by the label its page draws, on the card that holds it", () => {
    const at = (query: string) => (searchSettings(query, settingsSearchEntries({ mcpServers: false, connectedAccounts: false }, [])) ?? []).map((h) => [h.entry.page, h.card?.title ?? null]);
    expect(at("working folder")).toContainEqual(["workspace/folder", "New conversations"]);
    expect(at("automation")).toContainEqual(["papote/general", "Automations"]);
    expect(at("dark")).toContainEqual(["papote/appearance", "Theme"]);
    expect(at("model")).toEqual(expect.arrayContaining([["papote/general", "Auto title"], ["agents/model-tiers", null]]));
    expect(at("silence timeout")).toEqual([["workspace/limits", "Claude Code"]]);
    expect(at("folder path")).toEqual([["workspace/folder", "Folder"]]);
    for (const q of ["toast position", "corner", "bottom left"]) expect(at(q)).toContainEqual(["papote/notifications", "Toast position"]);
  });

  it("never finds MCP servers while its flag is off", () => {
    for (const query of ["mcp", "mcp servers", "outside", "servers"]) {
      expect(found(searchSettings(query, settingsSearchEntries({ mcpServers: false, connectedAccounts: false }, [])))).not.toContain(MCP_PAGE);
    }
    expect(found(searchSettings("mcp servers", settingsSearchEntries({ mcpServers: true, connectedAccounts: false }, [])))).toContain(MCP_PAGE);
  });

  it("finds Connected accounts by its name and its place only while its flag is on", () => {
    const real = (query: string, on: boolean) => found(searchSettings(query, settingsSearchEntries({ mcpServers: false, connectedAccounts: on }, [])));
    expect(real("connected accounts", false)).not.toContain(ACCOUNTS_PAGE);
    expect(real("connected accounts", true)).toContain(ACCOUNTS_PAGE);
    expect(real("oauth client", true)).toContain(ACCOUNTS_PAGE);
  });
});
