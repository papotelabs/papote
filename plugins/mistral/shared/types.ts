// What the backend's `status.read` answers (backend/src/plugin.rs): the core's `provider.status`
// for the Mistral provider, and how the views check it. The answer may come from another version
// of Papote, so nothing is drawn before it is checked; a model or tier row that does not read is
// left out rather than failing the whole answer, and a price that does not read is no price.

import type { KeyFound, ModelPriceUsd, ProviderModel, ProviderPluginStatus, ProviderState, Tier, TierRow } from "@papote/plugin";
import { isObject } from "@papote/plugin/view";

export type { KeyFound, ModelPriceUsd, ProviderModel, ProviderPluginStatus, ProviderState, Tier, TierRow };

/** The environment variable and the secret, as the provider names them, until an answer says. */
export const KEY_VARIABLE = "MISTRAL_API_KEY";

const STATES: readonly string[] = ["available", "not-configured", "not-supported-yet"] satisfies ProviderState[];
const FOUND: readonly string[] = ["env", "secret", "none", "locked"] satisfies KeyFound[];
const TIERS: readonly string[] = ["fast", "balanced", "best"] satisfies Tier[];

const isText = (v: unknown): v is string => typeof v === "string";
const textOrNull = (v: unknown): string | null => (typeof v === "string" ? v : null);
const tierOrNull = (v: unknown): Tier | null => (typeof v === "string" && TIERS.includes(v) ? (v as Tier) : null);
const isAmount = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v) && v >= 0;

/** A price in US dollars per million tokens, or null when it is none or does not read. */
export function priceOf(v: unknown): ModelPriceUsd | null {
  if (!isObject(v) || !isAmount(v.input) || !isAmount(v.output)) return null;
  return { input: v.input, output: v.output };
}

function modelOf(v: unknown): ProviderModel | null {
  if (!isObject(v) || !isText(v.id) || v.id.trim() === "") return null;
  return { id: v.id, label: isText(v.label) && v.label.trim() !== "" ? v.label : v.id, price: priceOf(v.price) };
}

function tierOf(v: unknown): TierRow | null {
  if (!isObject(v)) return null;
  const tier = tierOrNull(v.tier);
  if (tier === null) return null;
  return { tier, model: textOrNull(v.model), saved: textOrNull(v.saved), suggested: textOrNull(v.suggested), standsIn: tierOrNull(v.standsIn) };
}

/** A checked status: undefined when it is not one; unreadable models and tiers dropped. */
export function statusOf(v: unknown): ProviderPluginStatus | undefined {
  if (!isObject(v) || !isObject(v.key)) return undefined;
  if (!isText(v.state) || !STATES.includes(v.state)) return undefined;
  if (!isText(v.key.found) || !FOUND.includes(v.key.found)) return undefined;
  if (!Array.isArray(v.models) || !Array.isArray(v.tiers)) return undefined;
  const tiers = v.tiers.map(tierOf).filter((t): t is TierRow => t !== null);
  return {
    provider: isText(v.provider) ? v.provider : "mistral",
    label: isText(v.label) && v.label !== "" ? v.label : "Mistral",
    state: v.state as ProviderState,
    detail: isText(v.detail) ? v.detail : "",
    problem: (textOrNull(v.problem) as ProviderPluginStatus["problem"]),
    isDefault: v.isDefault === true,
    key: {
      found: v.key.found as KeyFound,
      variable: isText(v.key.variable) && v.key.variable !== "" ? v.key.variable : KEY_VARIABLE,
      secret: isText(v.key.secret) && v.key.secret !== "" ? v.key.secret : "apiKey",
    },
    models: v.models.map(modelOf).filter((m): m is ProviderModel => m !== null),
    modelsFrom: v.modelsFrom === "api" ? "api" : "built-in",
    listFailed: textOrNull(v.listFailed),
    tiers: TIERS.map((t) => tiers.find((r) => r.tier === t)).filter((r): r is TierRow => r !== undefined),
    detectedAt: typeof v.detectedAt === "number" && Number.isFinite(v.detectedAt) ? v.detectedAt : null,
  };
}
