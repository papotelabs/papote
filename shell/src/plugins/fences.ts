// `shell.fence` (wiki: Diagrams plugin › The core: `shell.fence`): which plugin draws the fenced
// blocks of each language, read from the `workspace/<slug>/plugins` snapshot. One per language:
// the highest `priority`, then the person's plugin order (the order plugins were added). A
// plugin that failed draws nothing. Pure, so the rule is tested without a page.

import type { FenceEntry } from "@bindings/FenceEntry";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { addedPlugins } from "./contributions";

export interface FenceOwner {
  plugin: PluginView;
  fence: FenceEntry;
  /** `<plugin>.<id>`. */
  key: string;
}

/** Fence language (lower case) → the plugin that draws it. */
export function fenceOwners(snapshot: PluginsSnapshot | undefined): Map<string, FenceOwner> {
  const owners = new Map<string, FenceOwner>();
  for (const plugin of addedPlugins(snapshot)) {
    if (plugin.state === "failed") continue;
    for (const fence of plugin.fences ?? []) {
      for (const lang of fence.langs) {
        const held = owners.get(lang);
        if (held === undefined || fence.priority > held.fence.priority) {
          owners.set(lang, { plugin, fence, key: `${plugin.id}.${fence.id}` });
        }
      }
    }
  }
  return owners;
}
