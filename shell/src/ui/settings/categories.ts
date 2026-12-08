// The Settings categories this build has a page for, in the order the left list shows them. A
// category is one entry here: its address segment, its label and icon, and its page. Pages are
// listed once their backend exists. Appearance needs no backend:
// the theme is kept in the webview's storage, and so are Notifications' preferences. The
// mockup's others (Usage & budget, plugins' pages) arrive with theirs.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import type { Component } from "solid-js";
import {
  SETTINGS_CATEGORY_IDS,
  findCategory,
  type SettingsCategoryId,
} from "../../state/settingsCategories";
import { Agents } from "./Agents";
import { Appearance } from "./Appearance";
import { Experimental } from "./Experimental";
import { General } from "./General";
import { KeyboardShortcuts } from "./KeyboardShortcuts";
import { Marketplace } from "./Marketplace";
import { McpServersRoot } from "./mcp/McpServers";
import { mcx } from "./mcp/mcpStrings";
import { Notifications } from "./Notifications";
import { pst } from "../../state/preparedSettingsStrings";
import { PreparedConversations } from "./PreparedConversations";
import { Providers } from "./Providers";
import { Secrets } from "./Secrets";
import { ThisWorkspace } from "./ThisWorkspace";

export interface SettingsCategory {
  /** `/settings/<id>`. */
  id: SettingsCategoryId;
  label: string;
  /** A Lucide icon name, drawn by Glyph. */
  icon: string;
  /** The left list's group heading. */
  group: string;
  page: Component<{ snapshot: WorkspaceSnapshot }>;
}

const ALL: Record<SettingsCategoryId, Omit<SettingsCategory, "id">> = {
  // Papote itself (its version and updates), for every workspace: the snapshot only picks the frame.
  general: { label: "General", icon: "settings", group: "Papote", page: General },
  "this-workspace": { label: "This workspace", icon: "kanban", group: "Papote", page: ThisWorkspace },
  // This computer's providers, Detect and the default for new conversations, for every workspace:
  // the snapshot only picks the frame. Between This workspace and Agents, as in the mockup.
  providers: { label: "Providers & models", icon: "brain", group: "Papote", page: Providers },
  // Each agent's default provider, model and effort in this workspace, after This workspace as in the mockup.
  agents: { label: "Agents", icon: "bot", group: "Papote", page: Agents },
  // The secret store, for the whole Papote: its state, what unlocks it, the secrets kept. After
  // Agents, as in the mockup (settings-secrets.html).
  secrets: { label: "Secrets", icon: "key", group: "Papote", page: Secrets },
  // For the whole Papote, not one workspace: the snapshot only names the workspace whose plugins
  // topic lists the catalogue, and whose tabs Open leads to. First in the list, in a group of its
  // own, so the plugins to add are seen before Papote's own settings.
  marketplace: { label: "Marketplace", icon: "package", group: "Plugins", page: Marketplace },
  // The external MCP servers (links), for the whole Papote, each turned on per workspace (`?ws`
  // picks which the switches act on). After Marketplace in the Plugins group, as in the mockup
  // (mcp-links/servers.html). Its sub pages, add and a link, are drawn by SettingsView from the route.
  mcp: { label: mcx("nav.label"), icon: "plug", group: "Plugins", page: McpServersRoot },
  // What reaches the person and how (toasts, sounds, desktop, Do not disturb), kept on this
  // computer for every workspace; between Usage & budget (not built) and Appearance, as in the mockup.
  notifications: { label: "Notifications", icon: "bell", group: "Papote", page: Notifications },
  // This computer's colour theme and panel motion, for every workspace; last in the Papote group, as in the mockup.
  appearance: { label: "Appearance", icon: "palette", group: "Papote", page: Appearance },
  // Every command's keys: the person's, for every workspace; `?ws` picks whose plugins are listed.
  "keyboard-shortcuts": { label: "Keyboard shortcuts", icon: "keyboard", group: "Papote", page: KeyboardShortcuts },
  // The workspace's presets of prepared conversations, plugins' and the person's own, with their
  // editor and each place's wand switch (`?ws` picks the workspace). After Keyboard shortcuts, as
  // the wiki places it (the mockup draws it after Agents).
  "prepared-conversations": { label: pst("title"), icon: "wand", group: "Papote", page: PreparedConversations },
  // The features not finished, each off until turned on here (Remote marketplace, Updates), for
  // the whole Papote on this computer; last in the Papote group, as in the mockup.
  experimental: { label: "Experimental", icon: "flask-conical", group: "Papote", page: Experimental },
};

/** In SETTINGS_CATEGORY_IDS's order: the pure list the tests resolve addresses against. */
export const SETTINGS_CATEGORIES: readonly SettingsCategory[] = SETTINGS_CATEGORY_IDS.map((id) => ({ id, ...ALL[id] }));

export { DEFAULT_CATEGORY } from "../../state/settingsCategories";

export function categoryOf(id: string | null): SettingsCategory | undefined {
  return findCategory(SETTINGS_CATEGORIES, id);
}
