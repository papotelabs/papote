// Settings' categories and their sub-pages as the left list draws them (mockup settings/redo,
// "Settings frame"): each category's icon, and each sub-page's icon and component. The tree itself
// (the address segments, their order, which pages show) is state/settingsCategories.ts; the labels
// are settingsViewStrings.ts's. A plugin added to the workspace has its page under Plugins, drawn
// by SettingsView (PluginSettings.tsx), and so are the pages under the Marketplace and MCP servers.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import type { Component } from "solid-js";
import {
  SETTINGS_CATEGORY_IDS,
  SETTINGS_PAGE_IDS,
  categoryOfPage,
  type SettingsCategoryId,
  type SettingsPageId,
} from "../../state/settingsCategories";
import { ConnectedAccounts } from "./accounts/ConnectedAccounts";
import { Agents } from "./Agents";
import { Appearance } from "./Appearance";
import { Experimental } from "./Experimental";
import { General } from "./General";
import { KeyboardShortcuts } from "./KeyboardShortcuts";
import { Marketplace } from "./Marketplace";
import { McpServersRoot } from "./mcp/McpServers";
import { Notifications } from "./Notifications";
import { PreparedConversations } from "./PreparedConversations";
import { Providers } from "./Providers";
import { Secrets } from "./Secrets";
import { ApprovalLevelsPage, RiskSizesPage } from "./AgentsPages";
import { PermissionsPage } from "./SecurityPages";
import { categoryLabel, pageLabel } from "./settingsViewStrings";
import { FolderPage, LimitsPage } from "./ThisWorkspace";
import { ModelTiers } from "./Tiers";
import { Updates } from "./Updates";

export interface SettingsCategory {
  /** `/settings/<id>/…`. */
  id: SettingsCategoryId;
  label: string;
  /** A Lucide icon name, drawn by Glyph. */
  icon: string;
}

export interface SettingsPage {
  /** `/settings/<id>`: the category, then the page. */
  id: SettingsPageId;
  category: SettingsCategoryId;
  label: string;
  icon: string;
  page: Component<{ snapshot: WorkspaceSnapshot }>;
}

const CATEGORY_ICONS: Record<SettingsCategoryId, string> = {
  papote: "settings",
  workspace: "kanban",
  agents: "brain",
  security: "shield",
  plugins: "package",
  experimental: "flask-conical",
};

const PAGES: Record<SettingsPageId, Pick<SettingsPage, "icon" | "page">> = {
  // Papote itself, for every workspace: the snapshot only picks the frame.
  "papote/general": { icon: "cog", page: General },
  "papote/updates": { icon: "download", page: Updates },
  // Kept on this computer, in the webview's storage: no backend.
  "papote/appearance": { icon: "palette", page: Appearance },
  "papote/notifications": { icon: "bell", page: Notifications },
  // The person's keys, for every workspace; `?ws` picks whose plugins are listed.
  "papote/keyboard-shortcuts": { icon: "keyboard", page: KeyboardShortcuts },
  // The `?ws` workspace's own settings.
  "workspace/folder": { icon: "folder", page: FolderPage },
  "workspace/limits": { icon: "gauge", page: LimitsPage },
  "workspace/prepared-conversations": { icon: "wand", page: PreparedConversations },
  // This computer's providers and tiers, then each agent's default in the `?ws` workspace.
  "agents/providers": { icon: "plug-zap", page: Providers },
  "agents/model-tiers": { icon: "layers", page: ModelTiers },
  "agents/agent-defaults": { icon: "bot", page: Agents },
  // What agents may do without asking, and what each permission weighs.
  "agents/approval-levels": { icon: "shield-check", page: ApprovalLevelsPage },
  "agents/risk-sizes": { icon: "scale", page: RiskSizesPage },
  // What the core's tool may reach in the `?ws` workspace, and the secret store.
  "security/permissions": { icon: "lock", page: PermissionsPage },
  "security/secrets": { icon: "key", page: Secrets },
  // The accounts at Google, Microsoft and Meta, for every workspace; listed only while the
  // experimental flag `connectedAccounts` is on.
  "security/connected-accounts": { icon: "circle-user-round", page: ConnectedAccounts },
  // For the whole Papote: the snapshot names the workspace whose plugins topic lists the
  // catalogue. Its store and install pages are drawn by SettingsView from the route.
  "plugins/marketplace": { icon: "package", page: Marketplace },
  "experimental/features": { icon: "flask-conical", page: Experimental },
  // The external MCP servers (links), each turned on per workspace. Its sub pages, add and a
  // link, are drawn by SettingsView from the route.
  "experimental/mcp-servers": { icon: "plug", page: McpServersRoot },
};

/** In the left list's order. */
export const SETTINGS_CATEGORIES: readonly SettingsCategory[] = SETTINGS_CATEGORY_IDS.map(settingsCategory);

/** Every sub-page, in the left list's order. */
export const SETTINGS_PAGES: readonly SettingsPage[] = SETTINGS_PAGE_IDS.map((id) => ({ id, category: categoryOfPage(id), label: pageLabel(id), ...PAGES[id] }));

export function settingsCategory(id: SettingsCategoryId): SettingsCategory {
  return { id, label: categoryLabel(id), icon: CATEGORY_ICONS[id] };
}
