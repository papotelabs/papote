// Settings › General's wire for "New workspaces go in" and "Auto title" (wiki: Updates and
// distribution › Settings › General; Conversations and agents › Auto title): `general.get`,
// `general.set` (a patch) and the `general.changed` notification (the whole view, to every
// connection, the sender included). `-32602` for a value the server refuses (a relative path, a UNC
// path, a file; an exact model no offered provider has), its message said under the field; `-32603`
// for a failed write. What comes off the wire is untrusted: anything else reads as `null`.

import type { AgentModel } from "@bindings/AgentModel";
import type { GeneralGetParams } from "@bindings/GeneralGetParams";
import type { GeneralSetParams } from "@bindings/GeneralSetParams";
import type { GeneralSettingsView } from "@bindings/GeneralSettingsView";
import type { Tier } from "@bindings/Tier";
import { isRecord, membersOf } from "./json";

/** The general settings' methods, merged into `Methods`. Instance-wide. */
export interface GeneralMethods {
  "general.get": { params: GeneralGetParams; result: GeneralSettingsView };
  /** A field left out keeps its value, `null` puts its default back; answers the view after the change, then `general.changed` follows. */
  "general.set": { params: GeneralSetParams; result: GeneralSettingsView };
}

/** The general settings' pushed message, part of `Incoming`. */
export type GeneralIncoming =
  /** The settings changed (`general.changed`), to every connection: no `seq`. */
  { kind: "general-changed"; view: GeneralSettingsView };

const textOrNull = (v: unknown): v is string | null => v === null || typeof v === "string";

const TIER_IDS = membersOf<Tier>({ fast: true, balanced: true, best: true });

/** The model that writes a title when none is saved, as the server falls back on it: the `fast` tier. */
export const DEFAULT_AUTO_TITLE_MODEL: AgentModel = { kind: "tier", tier: "fast" };

/** An `AgentModel`, when it reads as one: a tier this shell knows, or a provider and a model, both named. */
export function agentModelOf(value: unknown): AgentModel | null {
  if (!isRecord(value)) return null;
  if (value.kind === "tier") {
    const tier = TIER_IDS.find((t) => t === value.tier);
    return tier === undefined ? null : { kind: "tier", tier };
  }
  if (value.kind !== "exact") return null;
  const { provider, model } = value;
  if (typeof provider !== "string" || typeof model !== "string" || provider === "" || model === "") return null;
  return { kind: "exact", provider, model };
}

/**
 * The view, when it reads as one: each folder text or `null`, the auto title a boolean and its model
 * an `AgentModel`. A field a server omits reads as its default: `null` for a folder, on and the
 * `fast` tier for the auto title.
 */
export function generalChangedOf(value: unknown): GeneralSettingsView | null {
  if (!isRecord(value)) return null;
  const { newWorkspacesFolder = null, defaultNewWorkspacesFolder = null, autoTitle = true } = value;
  if (!textOrNull(newWorkspacesFolder) || !textOrNull(defaultNewWorkspacesFolder)) return null;
  if (typeof autoTitle !== "boolean") return null;
  const autoTitleModel = value.autoTitleModel === undefined ? DEFAULT_AUTO_TITLE_MODEL : agentModelOf(value.autoTitleModel);
  if (autoTitleModel === null) return null;
  return { newWorkspacesFolder, defaultNewWorkspacesFolder, autoTitle, autoTitleModel };
}
