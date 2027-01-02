// A folder setting in whole-machine scope (`format: "path"`, `pathScope: "absolute"`; wiki: Plugin
// manifest, "The form"): its value is a folder of this computer, kept in Papote's store rather than
// the settings file, and saving it needs the plugin's grant on it. `plugin.settings.set` refuses
// `-32002` `needs-grant` naming the item (`files.read:<folder>` or `files.write:<folder>`) and its
// size; the page asks the person (FolderGrantDialog) and, on yes, sends the same call with
// `grant: true`. Without the DOM: the page draws it.

import type { SettingSchema } from "@bindings/SettingSchema";
import type { SettingsPage } from "@bindings/SettingsPage";
import type { SettingsRefusal } from "@bindings/SettingsRefusal";
import type { SettingsRefusalData } from "@bindings/SettingsRefusalData";
import type { Size } from "@bindings/Size";
import { isRecord } from "../api/json";
import { RpcFailure, codes } from "../api/rpc";

/** Whether the setting is a folder of this computer, kept in Papote and saved with a grant. */
export function isMachineFolder(schema: SettingSchema): boolean {
  return schema.format === "path" && schema.pathScope === "absolute";
}

/** What the confirmation shows: the item granted, its size, what it allows, on which folder. */
export interface FolderGrantAsk {
  item: string;
  size: Size;
  access: "read" | "write";
  folder: string;
}

const REASONS: readonly string[] = ["file-invalid", "no-folder", "folder-gone", "changed", "needs-grant", "blocked", "awaiting-approval"] satisfies SettingsRefusal[];
const SIZES: readonly string[] = ["small", "medium", "large"] satisfies Size[];

/** The `data` of a `plugin.settings*` refusal (`-32002`), or null for any other failure. */
export function settingsRefusalOf(error: unknown): SettingsRefusalData | null {
  if (!(error instanceof RpcFailure) || error.code !== codes.conflict || !isRecord(error.data)) return null;
  const { reason, item, size } = error.data;
  if (typeof reason !== "string" || !REASONS.includes(reason)) return null;
  return {
    reason: reason as SettingsRefusal,
    ...(typeof item === "string" ? { item } : {}),
    ...(typeof size === "string" && SIZES.includes(size) ? { size: size as Size } : {}),
  };
}

/** The confirmation a `needs-grant` refusal calls for; null for another refusal or an item that is no folder's. */
export function grantAskOf(refusal: SettingsRefusalData | null): FolderGrantAsk | null {
  if (refusal?.reason !== "needs-grant" || refusal.item === undefined) return null;
  const m = /^files\.(read|write):(.+)$/.exec(refusal.item);
  if (!m?.[1] || !m[2]) return null;
  // A size the server left out is shown as the largest, never as less than it may be.
  return { item: refusal.item, size: refusal.size ?? "large", access: m[1] === "write" ? "write" : "read", folder: m[2] };
}

/** How one save went: saved (`granted` when a grant was accepted for it), or declined by the person. */
export type SettingSave = { status: "saved"; page: SettingsPage; granted: boolean } | { status: "declined" };

/**
 * Saves one setting. A machine folder refused `needs-grant` asks `confirm`; on yes it is sent again
 * with `grant: true`. Any other failure, the second send's too, is thrown as it came.
 */
export async function saveSetting(
  schema: SettingSchema,
  send: (grant: boolean) => Promise<SettingsPage>,
  confirm: (ask: FolderGrantAsk) => Promise<boolean>,
): Promise<SettingSave> {
  try {
    return { status: "saved", page: await send(false), granted: false };
  } catch (error) {
    const ask = isMachineFolder(schema) ? grantAskOf(settingsRefusalOf(error)) : null;
    if (ask === null) throw error;
    if (!(await confirm(ask))) return { status: "declined" };
    return { status: "saved", page: await send(true), granted: true };
  }
}
