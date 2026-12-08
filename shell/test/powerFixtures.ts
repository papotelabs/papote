// Plugins snapshots with power plugins, for the tests of their interface changes.

import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { UiSection } from "@bindings/UiSection";

function grant(id: string, power: boolean): PluginGrant {
  return { plugin: id, version: "1.0.0", permissions: {} as PluginGrant["permissions"], programPaths: {}, programChecks: [], backend: "wasm", componentSha256: null, addedAt: 1, allowedTools: [], power };
}

/** A plugin added with `ui`: power, running and added unless said otherwise; its name is its id upper-cased. */
export function powerPlugin(id: string, ui: Partial<UiSection>, options: { power?: boolean; state?: PluginView["state"]; added?: boolean } = {}): PluginView {
  return {
    id, name: id.toUpperCase(), version: "1.0.0", description: "", added: options.added === false ? null : grant(id, options.power ?? true), state: options.state ?? "running",
    keepAlive: false, error: null, keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [], commands: [], menus: [],
    viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], frames: {},
    ui: { replace: [], inject: [], styles: [], hooks: {}, ...ui },
  };
}

export function snapshotOf(...views: PluginView[]): PluginsSnapshot {
  return { plugins: Object.fromEntries(views.map((v) => [v.id, v])) };
}
