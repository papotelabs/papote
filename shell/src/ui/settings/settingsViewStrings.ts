// The words of Settings' frame (SettingsView.tsx): its name, the categories and their sub-pages as
// the side list and each page's title name them, the scope badge beside a title, the leads of the
// pages made of other pages' cards, and what it says with no workspace or no such page. As the
// other `*Strings.ts`: the shell's English catalogue for them, values put in by name
// (state/catalog.ts).

import { catalogue } from "../../state/catalog";
import type { SettingsCategoryId, SettingsPageId } from "../../state/settingsCategories";

const CATEGORIES: Record<`category.${SettingsCategoryId}`, string> = {
  "category.papote": "Papote",
  "category.workspace": "Workspace",
  "category.agents": "Agents & models",
  "category.security": "Security",
  "category.plugins": "Plugins",
  "category.experimental": "Experimental",
};

const PAGES: Record<`page.${SettingsPageId}`, string> = {
  "page.papote/general": "General",
  "page.papote/updates": "Updates",
  "page.papote/appearance": "Appearance",
  "page.papote/notifications": "Notifications",
  "page.papote/keyboard-shortcuts": "Keyboard shortcuts",
  "page.workspace/folder": "Folder",
  "page.workspace/limits": "Limits",
  "page.workspace/prepared-conversations": "Prepared conversations",
  "page.agents/providers": "Providers",
  "page.agents/model-tiers": "Model tiers",
  "page.agents/agent-defaults": "Agent defaults",
  "page.agents/approval-levels": "Approval levels",
  "page.agents/risk-sizes": "Risk sizes",
  "page.security/secrets": "Secrets",
  "page.security/connected-accounts": "Connected accounts",
  "page.plugins/marketplace": "Marketplace",
  "page.experimental/features": "Features",
  "page.experimental/mcp-servers": "MCP servers",
};

const EN = {
  title: "Settings",
  loading: "Loading your workspaces…",
  failed: "Your workspaces could not be listed: {error}",
  noWorkspace: "There is no workspace yet, so no workspace settings.",
  home: "Go to Home",
  noPage: "This settings page does not exist",
  noPageLine: "The link may be old or mistyped. Pick a page in the list of settings, or start from the workspace's folder.",
  toDefault: "Go to Workspace › Folder",
  // The side list
  "nav.pages": "{category}: its pages",
  // The search box above the side list, and what it finds
  "search.label": "Search the settings",
  "search.placeholder": "Search settings",
  "search.results": "Settings found",
  "search.count.one": "{count} page matches",
  "search.count.other": "{count} pages match",
  "search.none": "No setting matches",
  // The entry that starts a conversation with the Settings agent
  "ask.label": "Ask the Settings agent",
  "ask.title": "Start a conversation with the Settings agent: say what to change in plain words",
  // Above a page's title: the category it is in, then the page
  crumbs: "Breadcrumb",
  // The badge beside a page's title
  "scope.workspace": "This workspace",
  "scope.workspaceTitle": "Applies to {workspace} alone; the other workspaces keep their own",
  "scope.all": "Every workspace",
  "scope.allTitle": "Applies to this Papote, every workspace",
  "scope.template": "New workspaces",
  "scope.templateTitle": "The template each workspace created from now on starts from; existing workspaces keep their own",
  // The pages made of cards that were on This workspace, General, Providers & models and Agents
  "lead.papote/updates": "Papote's version, and how it updates.",
  "lead.workspace/folder": "{workspace}'s folder, then its avatar, then where its new conversations start.",
  "lead.workspace/limits": "How far a turn, a command and a plugin may go in {workspace}, and how long its Activity log is kept.",
  "lead.agents/model-tiers": "The model behind each tier, per provider.",
  "lead.agents/approval-levels": "What agents may do in {workspace} without asking, what they ask about and what is refused. {workspace} owns its levels and its Always deny list: changing them here changes no other workspace.",
  "lead.agents/approval-levels.template": "The levels and the Always deny list a workspace is given when it is created. Changing them here changes only the workspaces created later; existing workspaces keep their own.",
  "levels.toTemplate": "Edit the template for new workspaces",
  "levels.toWorkspace": "Back to the levels of {workspace}",
  "lead.agents/risk-sizes": "How much each permission weighs, which the approval levels judge by.",
  ...CATEGORIES,
  ...PAGES,
} as const;

/** The text of `key`, with `{name}` put in from `values`. */
export const sv = catalogue(EN).t;
/** The plural form of `base` for `count` (`search.count`). */
export const svCount = catalogue(EN).count;

/** A sub-page's lead, as its head writes it under the title; null for a page whose lead is its own file's. */
export function pageLead(id: SettingsPageId, workspace: string): string | null {
  const key = `lead.${id}`;
  return isLead(key) ? sv(key, { workspace }) : null;
}

function isLead(key: string): key is Extract<keyof typeof EN, `lead.${string}`> {
  return Object.hasOwn(EN, key);
}

/** A category's name, as the side list and a page's crumb write it. */
export function categoryLabel(id: SettingsCategoryId): string {
  return sv(`category.${id}`);
}

/** A sub-page's name, as the side list and its own title write it. */
export function pageLabel(id: SettingsPageId): string {
  return sv(`page.${id}`);
}
