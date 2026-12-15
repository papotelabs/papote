// `ui-agent-chip`'s pure part (wiki: Automated notes › The panel): a view's value
// `{ agent, provider?, model?, effort? }` read as untrusted, what the shell's chip shows for it, and
// the value a choice in the chip's panel makes. An option the value leaves out is shown as what a
// new conversation of that agent would run on now (Settings › Agents, as the backend resolves it,
// the agent file's tier included), and stays absent until the person chooses it: the run then
// resolves it itself.

import type { AgentDefaultView } from "@bindings/AgentDefaultView";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { Tier } from "@bindings/Tier";
import type { TiersView } from "@bindings/TiersView";
import { agentChipValueOf, type AgentChipValue } from "@papote/plugin";
import { ASSISTANT, applyPatch, defaults, fromResolved, modelOf, type Pame } from "./pame";
import { TIERS } from "./tiers";

export { agentChipValueOf, type AgentChipValue };

/** What a chip shows for a value that does not read: the Assistant, nothing chosen. */
export const UNREAD_VALUE: AgentChipValue = { agent: ASSISTANT };

/** Why a value is refused, told to the view (`bad-prop`). */
export const BAD_VALUE = "ui-agent-chip: `value` must be { agent, provider?, model?, effort? }: each a non-empty text of at most 200 characters, effort one of low, medium, high, max.";

/**
 * The agents' defaults of the chip's workspace (`settings.agents`): being read, read, none (no
 * workspace: Papote's default stands in, as in the New-conversation form), or failed (the read
 * failed: what the agent runs on is not known, and no other model is shown in its place).
 */
export type AgentRows = { status: "loading" } | { status: "ready"; rows: readonly AgentDefaultView[] } | { status: "none" } | { status: "failed" };

/**
 * What a new conversation of `agent` would run on: its resolved default in the workspace, else
 * Papote's default (the first provider and its default model). Null while it is not known yet, and
 * when the defaults could not be read.
 */
export function chipBase(agent: string, rows: AgentRows, options: ChoiceOptions | null): Pame | null {
  if (rows.status === "loading" || rows.status === "failed") return null;
  const row = rows.status === "ready" ? rows.rows.find((r) => r.name === agent) : undefined;
  if (row) return fromResolved(agent, row.resolved);
  const fallback = defaults(options);
  return fallback === null ? null : { ...fallback, agent };
}

/**
 * The tiers' models on each provider (`providers.tiers`): being read, read, none (a provider alone
 * then shows as though the agent's file named no tier), or failed (the read failed: the model the
 * file's tier maps to is not known, and no other is shown in its place).
 */
export type TierMaps = { status: "loading" } | { status: "ready"; view: TiersView } | { status: "none" } | { status: "failed" };

/** The tier a value's `model` names (`balanced`), which a run maps on its provider; null for a model (or none). */
export function valueTier(model: string | undefined): Tier | null {
  return TIERS.find((t) => t === model) ?? null;
}

/**
 * The agent file's tier and the tiers' models, which a value naming a provider alone, or a tier as
 * its model, is shown with.
 */
export interface FileTier {
  /** The tier the agent's file asks for (Settings › Agents' row); null: none, or not known. */
  asked: Tier | null;
  maps: TierMaps;
}

const NO_TIER: FileTier = { asked: null, maps: { status: "none" } };

/**
 * The tier `agent`'s file asks for, as its row in Settings › Agents tells it (`fileTier`), even
 * when a default naming a model replaced it in `resolved`: a run on another provider still maps it
 * there (`resolve_new`). Null when it names none, or there is no list.
 */
export function fileTier(agent: string, rows: AgentRows): Tier | null {
  if (rows.status !== "ready") return null;
  const row = rows.rows.find((r) => r.name === agent);
  return row?.fileTier ?? row?.tier?.asked ?? null;
}

/**
 * The model `tier` runs on `provider`, as the backend maps it: the tier's own, else the tier that
 * stands in for it. Null when no tier is mapped there, or the provider no longer offers the model.
 */
export function tierModel(view: TiersView, options: ChoiceOptions | null, provider: string, tier: Tier): string | null {
  const rows = view.providers.find((p) => p.provider === provider)?.tiers ?? [];
  const row = rows.find((r) => r.tier === tier);
  if (row === undefined) return null;
  const standsIn = row.standsIn;
  const model = row.model ?? (standsIn === null ? null : (rows.find((r) => r.tier === standsIn)?.model ?? null));
  if (model === null) return null;
  return options === null || modelOf(options, provider, model) !== undefined ? model : null;
}

/**
 * The model shown for a value's `model` on `provider`: a model as it is; a tier as the model it maps
 * to there, as a run maps it (`open_unattended`), else the tier's own name: while the mappings are
 * read (the chip stays drawn, its panel open, after the person picks a tier), when no model is
 * mapped there (the run then fails on it) or the mappings could not be read.
 */
function modelShown(model: string, provider: string, options: ChoiceOptions | null, maps: TierMaps): string {
  const tier = valueTier(model);
  if (tier === null || maps.status !== "ready") return model;
  return tierModel(maps.view, options, provider, tier) ?? model;
}

/**
 * The four values the chip shows: the value's own, and `base`'s for those it leaves out. A provider
 * without a model shows what a run resolves, as the backend does (`resolve_new`): `base`'s model
 * on `base`'s provider; on another, the model the agent file's tier maps to there, else `base`'s
 * model when that provider offers it, else its default one. The value keeps no model for it. A
 * tier named as the value's model shows the model it maps to on the provider shown; the value
 * keeps the tier. Never an approval level: the chip of a form has no Approval entry. Null while a
 * value that needs `base`, or the file tier's models, waits for it.
 */
export function shownPame(value: AgentChipValue, base: Pame | null, options: ChoiceOptions | null, tier: FileTier = NO_TIER): Pame | null {
  const { agent, provider, model } = value;
  if (provider !== undefined && model !== undefined) {
    return { agent, provider, model: modelShown(model, provider, options, tier.maps), effort: value.effort ?? base?.effort ?? null };
  }
  if (base === null) return null;
  const start: Pame = { agent, provider: base.provider, model: base.model, effort: value.effort ?? base.effort };
  if (provider === undefined) return model === undefined ? start : { ...start, model: modelShown(model, base.provider, options, tier.maps) };
  if (provider !== base.provider && tier.asked !== null) {
    if (tier.maps.status === "loading" || tier.maps.status === "failed") return null;
    const mapped = tier.maps.status === "ready" ? tierModel(tier.maps.view, options, provider, tier.asked) : null;
    if (mapped !== null) return { ...start, provider, model: mapped };
  }
  return applyPatch(options, start, { provider });
}

/**
 * The value after the person's choice `patch`, `shown` being what the chip showed. Another agent
 * keeps the options chosen and leaves the others to that agent's default; a provider or a model
 * sets both, as shown after the change (a provider alone takes its default model when it does not
 * offer the one shown); an effort sets the effort, `null` leaves it out again. An approval level is
 * never taken.
 */
export function chosenValue(value: AgentChipValue, shown: Pame, patch: ChoicePatch, options: ChoiceOptions | null): AgentChipValue {
  const next: AgentChipValue = { ...value };
  if (patch.agent !== undefined) next.agent = patch.agent;
  if (patch.provider !== undefined || patch.model !== undefined) {
    const model: ChoicePatch = { ...(patch.provider === undefined ? {} : { provider: patch.provider }), ...(patch.model === undefined ? {} : { model: patch.model }) };
    const after = applyPatch(options, shown, model);
    next.provider = after.provider;
    next.model = after.model;
  }
  if (patch.effort === null) delete next.effort;
  else if (patch.effort !== undefined) next.effort = patch.effort;
  return next;
}
