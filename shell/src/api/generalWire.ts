// Settings › General's "New workspaces go in" wire (wiki: Updates and distribution › Settings ›
// General): `general.get`, `general.set` and the `general.changed` notification (the whole view, to
// every connection, the sender included). `-32602` for a path the server refuses (relative, UNC, a
// file), its message said under the field; `-32603` for a failed write. What comes off the wire is
// untrusted: anything else reads as `null`.

import type { GeneralGetParams } from "@bindings/GeneralGetParams";
import type { GeneralSetParams } from "@bindings/GeneralSetParams";
import type { GeneralSettingsView } from "@bindings/GeneralSettingsView";
import { isRecord } from "./patch";

/** The general settings' methods, merged into `Methods`. Instance-wide. */
export interface GeneralMethods {
  "general.get": { params: GeneralGetParams; result: GeneralSettingsView };
  /** `null` puts the default back; answers the view after the change, then `general.changed` follows. */
  "general.set": { params: GeneralSetParams; result: GeneralSettingsView };
}

/** The general settings' pushed message, part of `Incoming`. */
export type GeneralIncoming =
  /** The settings changed (`general.changed`), to every connection: no `seq`. */
  { kind: "general-changed"; view: GeneralSettingsView };

const textOrNull = (v: unknown): v is string | null => v === null || typeof v === "string";

/** The view, when it reads as one: each folder text or `null`. A field a server omits reads as `null`. */
export function generalChangedOf(value: unknown): GeneralSettingsView | null {
  if (!isRecord(value)) return null;
  const { newWorkspacesFolder = null, defaultNewWorkspacesFolder = null } = value;
  if (!textOrNull(newWorkspacesFolder) || !textOrNull(defaultNewWorkspacesFolder)) return null;
  return { newWorkspacesFolder, defaultNewWorkspacesFolder };
}
