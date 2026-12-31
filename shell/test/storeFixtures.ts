// Fixtures for the store page tests: a plugin's `plugin.details` answer with nothing in it, and the
// pieces the tests fill in.

import type { PluginDetails } from "@bindings/PluginDetails";
import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";

export function details(over: Partial<PluginDetails> = {}): PluginDetails {
  return {
    id: "demo", name: "Demo", version: "1.2.0", api: 1, description: "A demo plugin.", aboutImages: [], screenshots: [], keywords: [],
    requires: [], requiredBy: [], ordering: [], unusableHere: [], programFlags: [], hostFlags: [], backend: null, programChecks: [],
    permissions: { files: { read: [], write: [], cache: [] }, programs: { always: [], detect: [] }, network: [], embed: [], secrets: [], host: [] },
    adds: { slots: [], tools: [], agents: [], settings: 0, offers: [] }, power: false, warnings: [], ...over,
  };
}

export function pluginView(id: string, over: Partial<PluginView> = {}): PluginView {
  return {
    id, name: id, version: "0.1.0", description: "", added: null, state: "idle", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {}, ...over,
  };
}

/** A grant: the plugin added to a workspace at `addedAt`. */
export function grantOf(id: string, addedAt = 1_700_000_000_000): PluginGrant {
  return {
    plugin: id, version: "0.1.0", permissions: details().permissions, programPaths: {}, programChecks: [], backend: "wasm",
    componentSha256: null, addedAt, allowedTools: [], power: false,
  };
}

export function snapshotOf(...views: PluginView[]): PluginsSnapshot {
  return { plugins: Object.fromEntries(views.map((v) => [v.id, v])) };
}
