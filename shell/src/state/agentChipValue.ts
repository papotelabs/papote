// `ui-agent-chip`'s pure part (wiki: Automated notes › The panel): a view's value
// `{ agent, provider?, model?, effort? }` read as untrusted, what the shell's chip shows for it, and
// the value a choice in the chip's panel makes. An option the value leaves out is shown as what a
// new conversation of that agent would run on now (Settings › Agents, as the backend resolves it),
// and stays absent until the person chooses it: the run then resolves it itself.

import type { AgentDefaultView } from "@bindings/AgentDefaultView";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ChoicePatch } from "@bindings/ChoicePatch";
import { agentChipValueOf, type AgentChipValue } from "@papote/plugin";
import { ASSISTANT, applyPatch, defaults, fromResolved, type Pame } from "./pame";

export { agentChipValueOf, type AgentChipValue };

/** What a chip shows for a value that does not read: the Assistant, nothing chosen. */
export const UNREAD_VALUE: AgentChipValue = { agent: ASSISTANT };

/** Why a value is refused, told to the view (`bad-prop`). */
export const BAD_VALUE = "ui-agent-chip: `value` must be { agent, provider?, model?, effort? }: each a non-empty text of at most 200 characters, effort one of low, medium, high, max.";

/**
 * The agents' defaults of the chip's workspace (`settings.agents`): being read, read, or none (no
 * workspace, or the read failed: Papote's default then stands in, as in the New-conversation form).
 */
export type AgentRows = { status: "loading" } | { status: "ready"; rows: readonly AgentDefaultView[] } | { status: "none" };

/**
 * What a new conversation of `agent` would run on: its resolved default in the workspace, else
 * Papote's default (the first provider and its default model). Null while it is not known yet.
 */
export function chipBase(agent: string, rows: AgentRows, options: ChoiceOptions | null): Pame | null {
  if (rows.status === "loading") return null;
  const row = rows.status === "ready" ? rows.rows.find((r) => r.name === agent) : undefined;
  if (row) return fromResolved(agent, row.resolved);
  const fallback = defaults(options);
  return fallback === null ? null : { ...fallback, agent };
}

/**
 * The four values the chip shows: the value's own, and `base`'s for those it leaves out. A provider
 * without a model shows the model `base` has when that provider offers it, else its default one.
 * Never an approval level: the chip of a form has no Approval entry. Null while a value that needs
 * `base` waits for it.
 */
export function shownPame(value: AgentChipValue, base: Pame | null, options: ChoiceOptions | null): Pame | null {
  const { agent, provider, model } = value;
  if (provider !== undefined && model !== undefined) return { agent, provider, model, effort: value.effort ?? base?.effort ?? null };
  if (base === null) return null;
  const start: Pame = { agent, provider: base.provider, model: base.model, effort: value.effort ?? base.effort };
  if (provider !== undefined) return applyPatch(options, start, { provider });
  return model === undefined ? start : { ...start, model };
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
