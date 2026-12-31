// What added plugins' manifests ask for beyond their grants outside a Reload (`plugin.ungranted`),
// and the confirmation closed on what it left (`plugin.dismissNew`). Kept apart from plugins.ts,
// which reads the address at load, so the install flow can use it anywhere.

import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { PluginReloadResult } from "@bindings/PluginReloadResult";
import { connection } from "./client";

/** What the added plugins' manifests ask for beyond their grants, every workspace, as `plugin.reload` answers it; changes nothing. */
export async function readUngranted(): Promise<PluginReloadResult[]> {
  return (await connection.request("plugin.ungranted", {})).plugins;
}

/** The card that showed `permissions` in `workspace` closed without granting them: recorded, so not asked again. */
export async function dismissNewPermissions(workspace: string, plugin: string, permissions: PluginPermissions): Promise<void> {
  await connection.request("plugin.dismissNew", { workspace, plugin, permissions });
}
