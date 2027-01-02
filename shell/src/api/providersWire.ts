// The `providers.changed` notification (wiki: Providers): the whole `ProvidersView` after each
// applied change of the provider list (a Detect from any window, one provider checked again for a
// plugin, a change of default, the Anthropic key moving), to every connection past `hello`, the
// sender included, in the order applied. No `seq`: one sent while the socket was down is found
// again by the `providers.list` of each reconnection. What comes off the wire is untrusted: a view
// that does not read as one reads as `null`, and the notification is dropped.

import type { ForcedBy } from "@bindings/ForcedBy";
import type { ModelOption } from "@bindings/ModelOption";
import type { ProviderKind } from "@bindings/ProviderKind";
import type { ProviderProblem } from "@bindings/ProviderProblem";
import type { ProviderState } from "@bindings/ProviderState";
import type { ProviderStatus } from "@bindings/ProviderStatus";
import type { ProvidersView } from "@bindings/ProvidersView";
import { isRecord, membersOf } from "./json";

/** The provider list's pushed message, part of `Incoming`. */
export type ProvidersIncoming =
  /** The provider list changed (`providers.changed`), to every connection: no `seq`. */
  { kind: "providers-changed"; view: ProvidersView };

const KINDS = membersOf<ProviderKind>({ api: true, "outside-agent": true, demo: true });
const STATES = membersOf<ProviderState>({ available: true, "not-configured": true, "not-supported-yet": true });
const PROBLEMS = membersOf<ProviderProblem>({
  "not-found": true, "no-model": true, "too-old": true, "not-signed-in": true, "check-failed": true, "no-key": true, locked: true, "bad-key": true,
});
const FORCES = membersOf<ForcedBy>({ PAPOTE_PROVIDER: true, "--provider": true });

const textOrNull = (v: unknown): v is string | null => v === null || typeof v === "string";

/** A model of the chip, by what the shell reads of it off this list: its id and name. */
function isModel(value: unknown): value is ModelOption {
  return isRecord(value) && typeof value.id === "string" && typeof value.label === "string";
}

const isText = (value: unknown): value is string => typeof value === "string";

/** One row, when its id, name, kind, state, models and problem read as the page draws them. */
function rowOf(value: unknown): ProviderStatus | null {
  if (!isRecord(value)) return null;
  const { id, label, detail, models, detectedModels, isDefault, defaultReason } = value;
  if (typeof id !== "string" || id === "" || typeof label !== "string" || typeof detail !== "string") return null;
  const kind = KINDS.find((k) => k === value.kind);
  const state = STATES.find((s) => s === value.state);
  if (kind === undefined || state === undefined || typeof isDefault !== "boolean" || !textOrNull(defaultReason)) return null;
  if (!Array.isArray(models) || !models.every(isModel)) return null;
  if (!Array.isArray(detectedModels) || !detectedModels.every(isText)) return null;
  const problem = value.problem === null || value.problem === undefined ? null : PROBLEMS.find((p) => p === value.problem);
  if (problem === undefined) return null;
  return { id, label, kind, state, detail, models, detectedModels, isDefault, defaultReason, problem };
}

/**
 * A `providers.changed`'s params, when they read as a `ProvidersView`: every row readable, the
 * detection time a number or null, the force one the shell knows or null, the saved default a
 * provider id or null. One row that does not read refuses the whole view: a partial list would
 * drop a provider from every window.
 */
export function providersChangedOf(value: unknown): ProvidersView | null {
  if (!isRecord(value) || !Array.isArray(value.providers)) return null;
  const { detectedAt, savedDefault } = value;
  if (detectedAt !== null && (typeof detectedAt !== "number" || !Number.isFinite(detectedAt))) return null;
  if (!textOrNull(savedDefault)) return null;
  const forcedBy = value.forcedBy === null ? null : FORCES.find((f) => f === value.forcedBy);
  if (forcedBy === undefined) return null;
  const providers: ProviderStatus[] = [];
  for (const item of value.providers as unknown[]) {
    const row = rowOf(item);
    if (row === null) return null;
    providers.push(row);
  }
  return { providers, detectedAt, forcedBy, savedDefault };
}
