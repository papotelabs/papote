// Settings › General's wire for "New workspaces go in", "Auto title" and the automations' two limits
// (wiki: Updates and distribution › Settings › General; Conversations and agents › Auto title;
// Automated notes › Limits): `general.get`,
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

/** A whole number a general setting takes: its least, its most and what applies when none is saved. */
export interface CountRange {
  min: number;
  max: number;
  default: number;
}

/** "Runs at once": how many automated runs go on at once across Papote (the server's `AUTOMATION_CONCURRENCY_RANGE`). */
export const AUTOMATION_CONCURRENCY: CountRange = { min: 1, max: 8, default: 2 };
/** "Runs kept per note": how many runs are kept of each automation (the server's `AUTOMATION_RUNS_KEPT_RANGE`). */
export const AUTOMATION_RUNS_KEPT: CountRange = { min: 1, max: 50, default: 5 };

/** A count as the view carries it: the default when omitted, a whole number of at least 1, else null. */
function countOf(value: unknown, range: CountRange): number | null {
  if (value === undefined) return range.default;
  return typeof value === "number" && Number.isInteger(value) && value >= 1 ? value : null;
}

/**
 * The view, when it reads as one: each folder text or `null`, the auto title a boolean and its model
 * an `AgentModel`, the automations' two counts whole numbers. A field a server omits reads as its
 * default: `null` for a folder, on and the `fast` tier for the auto title, 2 runs at once, 5 kept.
 */
export function generalChangedOf(value: unknown): GeneralSettingsView | null {
  if (!isRecord(value)) return null;
  const { newWorkspacesFolder = null, defaultNewWorkspacesFolder = null, autoTitle = true } = value;
  if (!textOrNull(newWorkspacesFolder) || !textOrNull(defaultNewWorkspacesFolder)) return null;
  if (typeof autoTitle !== "boolean") return null;
  const autoTitleModel = value.autoTitleModel === undefined ? DEFAULT_AUTO_TITLE_MODEL : agentModelOf(value.autoTitleModel);
  if (autoTitleModel === null) return null;
  const automationConcurrency = countOf(value.automationConcurrency, AUTOMATION_CONCURRENCY);
  const automationRunsKept = countOf(value.automationRunsKept, AUTOMATION_RUNS_KEPT);
  if (automationConcurrency === null || automationRunsKept === null) return null;
  return { newWorkspacesFolder, defaultNewWorkspacesFolder, autoTitle, autoTitleModel, automationConcurrency, automationRunsKept };
}
