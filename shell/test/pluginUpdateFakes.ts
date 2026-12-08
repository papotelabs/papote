// The plugin update tests' fakes, shared by pluginUpdates.test.ts and updateAllPapote.test.ts:
// an offer, its plan and the answers of `plugin.sourcePlan` and `plugin.install`.

import type { InstallPlan } from "@bindings/InstallPlan";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { UpdateOffer } from "@bindings/UpdateOffer";

export function perms(over: Partial<PluginPermissions> = {}): PluginPermissions {
  return { files: { read: [], write: [], cache: [] }, programs: { always: [], detect: [] }, network: [], embed: [], secrets: [], host: [], ...over };
}
export function offer(plugin: string, over: Partial<UpdateOffer> = {}): UpdateOffer {
  return { plugin, installed: "1.0.0", offered: "1.1.0", source: "acme", security: false, change: "minor", activeYanked: false, automatic: false, ...over };
}
export function plan(plugin: string, over: Partial<InstallPlan> = {}): InstallPlan {
  return {
    plugin,
    name: plugin,
    version: "1.1.0",
    kind: "update",
    replaces: "1.0.0",
    checksum: "00",
    permissions: { added: perms(), removed: perms(), addedItems: [], removedItems: [] },
    powers: {
      agentsAdded: [],
      noteChanged: false,
      confirmRemoved: [],
      slotsAdded: [],
      sensitiveDropped: [],
      actingViewsAdded: [],
      linksAdded: [],
      fenceLangsAdded: [],
      uiAdded: [],
      globalKeysAdded: [],
    },
    conflicts: [],
    shadowedByLocal: false,
    problems: [],
    ...over,
  };
}
export const planResult = (p: InstallPlan) => ({ planId: `plan-${p.plugin}`, plan: p });
export const installed = (plugin: string, kind: "update" | null = "update") => ({ plugin, version: kind ? "1.1.0" : "1.0.0", kind, ungranted: [] });
