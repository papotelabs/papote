// Settings' tree (state/settingsCategories.ts): the categories and their sub-pages, which of them
// the side list shows, where a category alone and `/settings` alone lead, and where every address
// of the earlier flat list leads now, its query and fragment kept and the part a fragment names
// followed to the page that holds it.

import { describe, expect, it } from "vitest";
import { parseRoute, redirectTarget, settingsHref } from "../src/state/routes";
import {
  DEFAULT_PAGE,
  MOVED_ANCHORS,
  MOVED_PAGES,
  MOVED_SUBPAGES,
  REMOVED_PAGES,
  SETTINGS_CATEGORY_IDS,
  SETTINGS_PAGE_IDS,
  SETTINGS_TREE,
  categoryOfPage,
  firstPage,
  isCategory,
  movedPage,
  movedSubpage,
  pageIdOf,
  removedPage,
  visiblePages,
} from "../src/state/settingsCategories";

/** Where the address `path` + `search` + `hash` ends up: itself, or what its redirect leads to. */
function lands(path: string, search = "", hash = ""): string {
  const route = parseRoute(path);
  return route.name === "redirect" ? redirectTarget(route, search, hash) : `${path}${search}${hash}`;
}

describe("the tree", () => {
  it("lists the categories and their sub-pages in the side list's order", () => {
    expect(SETTINGS_CATEGORY_IDS).toEqual(["papote", "workspace", "agents", "security", "plugins", "experimental"]);
    expect(SETTINGS_PAGE_IDS).toEqual([
      "papote/general", "papote/updates", "papote/appearance", "papote/notifications", "papote/keyboard-shortcuts",
      "workspace/folder", "workspace/limits", "workspace/prepared-conversations",
      "agents/providers", "agents/model-tiers", "agents/agent-defaults", "agents/approval-levels", "agents/risk-sizes",
      "security/secrets", "security/connected-accounts",
      "plugins/marketplace",
      "experimental/features", "experimental/mcp-servers",
    ]);
    // Activity has no page of its own: its card is on Limits.
    expect(SETTINGS_PAGE_IDS.some((p) => p.includes("activity"))).toBe(false);
  });

  it("names a page by its category and segment, and nothing else", () => {
    expect(pageIdOf("workspace", "limits")).toBe("workspace/limits");
    expect(pageIdOf("workspace", "providers")).toBeNull();
    expect(pageIdOf("workspace", null)).toBeNull();
    expect(pageIdOf(null, "limits")).toBeNull();
    expect(pageIdOf("workspace/limits", "")).toBeNull();
    expect(categoryOfPage("agents/model-tiers")).toBe("agents");
    expect(isCategory("security")).toBe(true);
    expect(isCategory("this-workspace")).toBe(false);
  });

  it("opens Workspace › Folder from /settings alone, and each category on its first page", () => {
    expect(DEFAULT_PAGE).toBe("workspace/folder");
    expect(parseRoute("/settings")).toEqual({ name: "settings", category: null, page: null, plugin: null });
    for (const c of SETTINGS_TREE) expect(firstPage(c.id), c.id).toBe(`${c.id}/${c.pages[0]}`);
    expect(lands("/settings/papote", "?ws=dev")).toBe("/settings/papote/general?ws=dev");
    expect(lands("/settings/workspace", "?ws=dev")).toBe("/settings/workspace/folder?ws=dev");
    expect(lands("/settings/security")).toBe("/settings/security/secrets");
    expect(lands("/settings/plugins", "?ws=dev&show=added")).toBe("/settings/plugins/marketplace?ws=dev&show=added");
  });

  it("shows MCP servers and Connected accounts only while their flag is on", () => {
    const off = { mcpServers: false, connectedAccounts: false };
    const on = { mcpServers: true, connectedAccounts: true };
    expect(visiblePages("experimental", off)).toEqual(["experimental/features"]);
    expect(visiblePages("experimental", { ...off, mcpServers: true })).toEqual(["experimental/features", "experimental/mcp-servers"]);
    // Connected accounts sits after Secrets, its tokens being kept in the secret store.
    expect(visiblePages("security", off)).toEqual(["security/secrets"]);
    expect(visiblePages("security", { ...off, connectedAccounts: true })).toEqual(["security/secrets", "security/connected-accounts"]);
    expect(visiblePages("security", { ...off, mcpServers: true })).toEqual(visiblePages("security", off));
    // No other category is gated.
    for (const c of SETTINGS_CATEGORY_IDS.filter((id) => id !== "experimental" && id !== "security")) {
      expect(visiblePages(c, off), c).toEqual(visiblePages(c, on));
      expect(visiblePages(c, off), c).toEqual(SETTINGS_PAGE_IDS.filter((p) => categoryOfPage(p) === c));
    }
    // The pages keep their address while hidden: the frame says the feature is off.
    expect(parseRoute("/settings/experimental/mcp-servers")).toEqual({ name: "settings", category: "experimental", page: "mcp-servers", plugin: null });
    expect(parseRoute("/settings/security/connected-accounts")).toEqual({ name: "settings", category: "security", page: "connected-accounts", plugin: null });
  });
});

describe("the addresses of the earlier flat list", () => {
  it("leads each to its new page, the query kept", () => {
    const moved: Record<string, string> = {
      general: "papote/general",
      appearance: "papote/appearance",
      notifications: "papote/notifications",
      "keyboard-shortcuts": "papote/keyboard-shortcuts",
      "this-workspace": "workspace/folder",
      "prepared-conversations": "workspace/prepared-conversations",
      providers: "agents/providers",
      agents: "agents/agent-defaults",
      secrets: "security/secrets",
      marketplace: "plugins/marketplace",
      mcp: "experimental/mcp-servers",
      experimental: "experimental/features",
    };
    expect(MOVED_PAGES).toEqual(moved);
    for (const [old, page] of Object.entries(moved)) {
      expect(lands(`/settings/${old}`, "?ws=dev"), old).toBe(`/settings/${page}?ws=dev`);
      expect(lands(`/settings/${old}/`), old).toBe(`/settings/${page}`);
      expect(SETTINGS_PAGE_IDS, old).toContain(page);
    }
  });

  it("is a redirect that names the old id, so the app replaces the address rather than pushing one", () => {
    expect(parseRoute("/settings/this-workspace")).toEqual({ name: "redirect", to: "/settings/workspace/folder", keep: true, moved: "this-workspace" });
    // `agents` and `experimental` are categories now: the page they were wins over the category's first page.
    expect(parseRoute("/settings/agents")).toEqual({ name: "redirect", to: "/settings/agents/agent-defaults", keep: true, moved: "agents" });
    expect(lands("/settings/experimental")).toBe("/settings/experimental/features");
  });

  it("follows the part a fragment names to the page that holds it now", () => {
    expect(lands("/settings/agents", "?ws=dev", "#approval-levels")).toBe("/settings/agents/approval-levels?ws=dev#approval-levels");
    expect(lands("/settings/agents", "?ws=dev", "#risk-sizes")).toBe("/settings/agents/risk-sizes?ws=dev#risk-sizes");
    expect(lands("/settings/providers", "", "#tiers")).toBe("/settings/agents/model-tiers#tiers");
    expect(lands("/settings/providers", "", "#providers")).toBe("/settings/agents/providers#providers");
    expect(lands("/settings/general", "", "#papote")).toBe("/settings/papote/updates#papote");
    expect(lands("/settings/general", "", "#logs")).toBe("/settings/papote/general#logs");
    // Papote's own permissions are gone: their old anchor leads to the workspace's approval levels.
    expect(lands("/settings/this-workspace", "?ws=dev", "#core-grant")).toBe("/settings/agents/approval-levels?ws=dev#core-grant");
    expect(lands("/settings/this-workspace", "?ws=dev", "#workspace-levels")).toBe("/settings/agents/approval-levels?ws=dev#workspace-levels");
    // The update settings' sections, which went with them to Updates.
    for (const anchor of ["ch", "chk", "inst"]) {
      expect(lands("/settings/general", "", `#${anchor}`), anchor).toBe(`/settings/papote/updates#${anchor}`);
    }
    for (const anchor of ["per-turn-cap", "idle-stop", "activity-retention", "command-settings", "command-limits-section", "claude-settings"]) {
      expect(lands("/settings/this-workspace", "?ws=dev", `#${anchor}`), anchor).toBe(`/settings/workspace/limits?ws=dev#${anchor}`);
    }
    for (const anchor of ["workspace-folder", "workspace-avatar", "own-working-folder"]) {
      expect(lands("/settings/this-workspace", "?ws=dev", `#${anchor}`), anchor).toBe(`/settings/workspace/folder?ws=dev#${anchor}`);
    }
  });

  it("keeps a fragment it does not know on the page's default, and reads an escaped one", () => {
    expect(lands("/settings/agents", "", "#gone")).toBe("/settings/agents/agent-defaults#gone");
    expect(lands("/settings/agents", "", "#approval%2Dlevels")).toBe("/settings/agents/approval-levels#approval%2Dlevels");
    expect(movedPage("agents", "")).toBe("agents/agent-defaults");
    expect(movedPage("usage", "tiers")).toBeNull();
  });

  it("moves a part only from the page that had it, to a page of the tree", () => {
    for (const [old, anchors] of Object.entries(MOVED_ANCHORS)) {
      expect(Object.keys(MOVED_PAGES), old).toContain(old);
      for (const [anchor, page] of Object.entries(anchors)) {
        expect(SETTINGS_PAGE_IDS, `${old}#${anchor}`).toContain(page);
        expect(page, `${old}#${anchor}`).not.toBe(MOVED_PAGES[old]);
      }
    }
    // `tiers` was on Providers & models, never on Agents.
    expect(lands("/settings/agents", "", "#tiers")).toBe("/settings/agents/agent-defaults#tiers");
  });

  it("leads a sub-page since removed to the page that took it over, its query and fragment kept", () => {
    expect(REMOVED_PAGES).toEqual({ "security/permissions": "agents/approval-levels" });
    expect(parseRoute("/settings/security/permissions")).toEqual({ name: "redirect", to: "/settings/agents/approval-levels", keep: true });
    expect(lands("/settings/security/permissions", "?ws=dev")).toBe("/settings/agents/approval-levels?ws=dev");
    expect(lands("/settings/security/permissions", "?ws=dev", "#core-grant")).toBe("/settings/agents/approval-levels?ws=dev#core-grant");
    expect(removedPage("security", "risk-sizes")).toBeNull();
    expect(removedPage("security", "toString")).toBeNull();
    expect(removedPage(null, "permissions")).toBeNull();
    // A page removed is in no list, and what it leads to is.
    for (const [old, page] of Object.entries(REMOVED_PAGES)) {
      expect(SETTINGS_PAGE_IDS, old).not.toContain(old);
      expect(SETTINGS_PAGE_IDS, old).toContain(page);
    }
    // Under it nothing is kept: no page of that name has sub-pages.
    expect(parseRoute("/settings/security/permissions/x").name).toBe("not-found");
  });

  it("leads the sub-pages that moved category to their new address, the query and fragment kept", () => {
    expect(MOVED_SUBPAGES).toEqual({ "security/approval-levels": "agents/approval-levels", "security/risk-sizes": "agents/risk-sizes" });
    expect(parseRoute("/settings/security/approval-levels")).toEqual({ name: "redirect", to: "/settings/agents/approval-levels", keep: true });
    expect(lands("/settings/security/approval-levels", "?ws=dev", "#approval-levels")).toBe("/settings/agents/approval-levels?ws=dev#approval-levels");
    expect(lands("/settings/security/risk-sizes", "?ws=dev", "#risk-sizes")).toBe("/settings/agents/risk-sizes?ws=dev#risk-sizes");
    expect(lands("/settings/security/approval-levels", "", "#workspace-levels")).toBe("/settings/agents/approval-levels#workspace-levels");
    // Every old address is no page of the tree, and its new one is.
    for (const [old, page] of Object.entries(MOVED_SUBPAGES)) {
      expect(SETTINGS_PAGE_IDS, old).not.toContain(old);
      expect(SETTINGS_PAGE_IDS, old).toContain(page);
    }
    expect(movedSubpage("security", "permissions")).toBeNull();
    expect(movedSubpage("security", "__proto__")).toBeNull();
    // Only the page itself moves: nothing is under it.
    expect(parseRoute("/settings/security/approval-levels/x").name).toBe("not-found");
  });

  it("leaves a new address alone", () => {
    for (const id of SETTINGS_PAGE_IDS) expect(parseRoute(settingsHref(id)).name, id).toBe("settings");
    expect(parseRoute("/settings/plugins/plugin/files").name).toBe("settings");
  });
});
