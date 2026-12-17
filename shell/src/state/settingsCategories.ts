// Settings' tree of categories and their sub-pages, by address segment: `/settings/<category>/<page>`
// (wiki: URL format). Pure: the labels, icons and components are ui/settings/categories.ts's. Also
// where the addresses of the earlier flat list (`/settings/<id>`) now lead, so an old link, a
// bookmark or a `show:` link written before still lands on the right page.

/** The categories in the left list's order, each with its sub-pages in theirs. */
export const SETTINGS_TREE = [
  { id: "papote", pages: ["general", "updates", "appearance", "notifications", "keyboard-shortcuts"] },
  { id: "workspace", pages: ["folder", "limits", "prepared-conversations"] },
  { id: "agents", pages: ["providers", "model-tiers", "agent-defaults", "approval-levels", "risk-sizes"] },
  // `connected-accounts` is listed only while the experimental flag `connectedAccounts` is on.
  { id: "security", pages: ["secrets", "connected-accounts"] },
  // Then one page per plugin added to the workspace, `/settings/plugins/plugin/<plugin id>`.
  { id: "plugins", pages: ["marketplace"] },
  // `mcp-servers` is listed only while the experimental flag `mcpServers` is on.
  { id: "experimental", pages: ["features", "mcp-servers"] },
] as const;

type Tree = (typeof SETTINGS_TREE)[number];
export type SettingsCategoryId = Tree["id"];
/** A sub-page, as its address writes it after `/settings/`: `workspace/folder`. */
export type SettingsPageId = { [C in Tree as C["id"]]: `${C["id"]}/${C["pages"][number]}` }[SettingsCategoryId];

export const SETTINGS_CATEGORY_IDS: readonly SettingsCategoryId[] = SETTINGS_TREE.map((c) => c.id);

/** Every sub-page, in the list's order. */
export const SETTINGS_PAGE_IDS: readonly SettingsPageId[] = SETTINGS_TREE.flatMap((c) => c.pages.map((p) => `${c.id}/${p}` as SettingsPageId));

/** `/settings` alone opens Workspace › Folder (wiki: URL format), though Papote comes first in the list. */
export const DEFAULT_PAGE: SettingsPageId = "workspace/folder";

/** The Marketplace, under which the store and install pages are. */
export const MARKETPLACE_PAGE: SettingsPageId = "plugins/marketplace";
/**
 * The segment under `/settings/plugins/` before a plugin's id on its settings page
 * (`/settings/plugins/plugin/<id>`): no page of the Plugins category has it, so every id has an
 * address, `marketplace` included.
 */
export const PLUGIN_PAGE_SEGMENT = "plugin";
/** Experimental › MCP servers, under which the add form and a link's page are. */
export const MCP_PAGE: SettingsPageId = "experimental/mcp-servers";
/** Security › Connected accounts, beside Secrets: the accounts' tokens are kept in the secret store. */
export const ACCOUNTS_PAGE: SettingsPageId = "security/connected-accounts";

export function isCategory(id: string): id is SettingsCategoryId {
  return SETTINGS_TREE.some((c) => c.id === id);
}

/** The sub-page `/settings/<category>/<page>` names; null when the tree has none. */
export function pageIdOf(category: string | null, page: string | null): SettingsPageId | null {
  if (category === null || page === null) return null;
  const id = `${category}/${page}`;
  return SETTINGS_PAGE_IDS.find((p) => p === id) ?? null;
}

/** The category of a sub-page. */
export function categoryOfPage(page: SettingsPageId): SettingsCategoryId {
  const [category = ""] = page.split("/");
  return SETTINGS_CATEGORY_IDS.find((c) => c === category) ?? "workspace";
}

/** What decides which sub-pages the list shows. */
export interface PageGates {
  /** The experimental flag `mcpServers`. */
  mcpServers: boolean;
  /** The experimental flag `connectedAccounts`. */
  connectedAccounts: boolean;
}

/** Whether the list shows `page` under `gates`: MCP servers and Connected accounts only while their flag is on. */
function shown(page: SettingsPageId, gates: PageGates): boolean {
  if (page === MCP_PAGE) return gates.mcpServers;
  if (page === ACCOUNTS_PAGE) return gates.connectedAccounts;
  return true;
}

/** A category's sub-pages as the list shows them. */
export function visiblePages(category: SettingsCategoryId, gates: PageGates): SettingsPageId[] {
  return SETTINGS_PAGE_IDS.filter((p) => categoryOfPage(p) === category && shown(p, gates));
}

/** Where a category's own entry leads: its first sub-page. */
export function firstPage(category: SettingsCategoryId): SettingsPageId {
  return SETTINGS_PAGE_IDS.find((p) => categoryOfPage(p) === category) ?? DEFAULT_PAGE;
}

/**
 * Where each address of the earlier flat list leads: `/settings/<old id>` opens the page that
 * holds most of what it showed. The old `marketplace` and `mcp` also had pages under them
 * (`/settings/marketplace/<plugin>`, `/settings/mcp/add`): those keep their tail under the new page.
 */
export const MOVED_PAGES: Readonly<Record<string, SettingsPageId>> = {
  general: "papote/general",
  appearance: "papote/appearance",
  notifications: "papote/notifications",
  "keyboard-shortcuts": "papote/keyboard-shortcuts",
  "this-workspace": "workspace/folder",
  "prepared-conversations": "workspace/prepared-conversations",
  providers: "agents/providers",
  agents: "agents/agent-defaults",
  secrets: "security/secrets",
  marketplace: MARKETPLACE_PAGE,
  mcp: MCP_PAGE,
  experimental: "experimental/features",
};

/**
 * The parts of an old page that went to another page than the rest of it, by the fragment a link
 * names them with (`/settings/agents#approval-levels`): the address follows the part.
 */
export const MOVED_ANCHORS: Readonly<Record<string, Readonly<Record<string, SettingsPageId>>>> = {
  general: {
    papote: "papote/updates",
    advanced: "papote/updates",
    // The update settings' own sections (GeneralAdvanced.tsx), now on Updates.
    ch: "papote/updates",
    chk: "papote/updates",
    inst: "papote/updates",
  },
  "this-workspace": {
    "per-turn-cap": "workspace/limits",
    "idle-stop": "workspace/limits",
    "activity-retention": "workspace/limits",
    "command-settings": "workspace/limits",
    "command-limits": "workspace/limits",
    "command-limits-section": "workspace/limits",
    "claude-settings": "workspace/limits",
    advanced: "workspace/limits",
    // Papote's own permissions are gone: the workspace's levels and Always deny answer now.
    "core-grant": "agents/approval-levels",
    "workspace-levels": "agents/approval-levels",
  },
  providers: { tiers: "agents/model-tiers" },
  agents: {
    "approval-levels": "agents/approval-levels",
    "risk-sizes": "agents/risk-sizes",
  },
};

/**
 * Sub-pages of the tree since removed, by the address they had after `/settings/`: each leads to
 * the page that took over what it showed (`MOVED_PAGES` maps only the flat list's ids).
 */
export const REMOVED_PAGES: Readonly<Record<string, SettingsPageId>> = {
  // Papote's own permissions (the core grant) were folded into the workspace's approval levels.
  "security/permissions": "agents/approval-levels",
};

/** Where the removed sub-page `/settings/<category>/<page>` leads now; null for one never removed. */
export function removedPage(category: string | null, page: string | null): SettingsPageId | null {
  if (category === null || page === null) return null;
  const id = `${category}/${page}`;
  return Object.hasOwn(REMOVED_PAGES, id) ? (REMOVED_PAGES[id] ?? null) : null;
}

/**
 * Sub-pages that moved to another category, by their old `<category>/<page>`: Approval levels and
 * Risk sizes were under Security before Agents, where people looked for them.
 */
export const MOVED_SUBPAGES: Readonly<Record<string, SettingsPageId>> = {
  "security/approval-levels": "agents/approval-levels",
  "security/risk-sizes": "agents/risk-sizes",
};

/** Where the old `/settings/<category>/<page>` leads now; null for one that did not move. */
export function movedSubpage(category: string, page: string): SettingsPageId | null {
  const old = `${category}/${page}`;
  return Object.hasOwn(MOVED_SUBPAGES, old) ? (MOVED_SUBPAGES[old] ?? null) : null;
}

/** Where `/settings/<old id>#<fragment>` leads now; null for an id the flat list never had. */
export function movedPage(old: string, fragment: string): SettingsPageId | null {
  if (!Object.hasOwn(MOVED_PAGES, old)) return null;
  const anchors = MOVED_ANCHORS[old];
  const byAnchor = anchors !== undefined && Object.hasOwn(anchors, fragment) ? anchors[fragment] : undefined;
  return byAnchor ?? MOVED_PAGES[old] ?? null;
}
