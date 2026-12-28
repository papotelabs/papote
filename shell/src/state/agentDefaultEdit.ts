// Settings › Agents' pure part (wiki: Agent protocol, Settings › Agents): how one change of a
// select becomes the agent's new default in a workspace, and how a default or what it resolves to
// is named. Each field left out falls through to the next step; a model needs its provider.

import type { AgentDefault } from "@bindings/AgentDefault";
import type { AgentModel } from "@bindings/AgentModel";
import type { ApprovalMode } from "@bindings/ApprovalMode";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { Effort } from "@bindings/Effort";
import type { GeneralAgentDefaultView } from "@bindings/GeneralAgentDefaultView";
import type { ResolvedChoice } from "@bindings/ResolvedChoice";
import type { SettingsSetGeneralAgentDefaultParams } from "@bindings/SettingsSetGeneralAgentDefaultParams";
import { EFFORTS, chipEffort, effortLabel, modelOf, providerLabel, providerOf, shownModel } from "./pame";

/** The default without its absent fields; null when nothing is left, which clears it. */
export function normalizeDefault(value: AgentDefault): AgentDefault | null {
  const out: AgentDefault = {};
  if (value.provider !== undefined) out.provider = value.provider;
  if (value.provider !== undefined && value.model !== undefined) out.model = value.model;
  if (value.effort !== undefined) out.effort = value.effort;
  if (value.approvalMode !== undefined) out.approvalMode = value.approvalMode;
  return Object.keys(out).length === 0 ? null : out;
}

/** The params that set the general default to `value`: every field it keeps, none when it is cleared. */
export function generalDefaultParams(workspace: string, value: AgentDefault | null): SettingsSetGeneralAgentDefaultParams {
  const params: SettingsSetGeneralAgentDefaultParams = { workspace };
  const kept = value === null ? null : normalizeDefault(value);
  if (kept?.provider !== undefined) params.provider = kept.provider;
  if (kept?.model !== undefined) params.model = kept.model;
  if (kept?.effort !== undefined) params.effort = kept.effort;
  if (kept?.approvalMode !== undefined) params.approvalMode = kept.approvalMode;
  return params;
}

/** The general default as an agent default (the view without its `unavailable` flag); null when nothing is set. */
export function generalAsDefault(view: GeneralAgentDefaultView | null): AgentDefault | null {
  if (view === null) return null;
  return normalizeDefault({ provider: view.provider, model: view.model, effort: view.effort, approvalMode: view.approvalMode });
}

/** Sets or unsets when a new conversation's commands ask first. */
export function withApproval(current: AgentDefault | null, mode: ApprovalMode | null): AgentDefault | null {
  const next: AgentDefault = { ...current };
  if (mode === null) delete next.approvalMode;
  else next.approvalMode = mode;
  return normalizeDefault(next);
}

/** A select's value as an approval level (Papote's or the person's own); the empty "Not set" is null. */
export function parseApproval(value: string): ApprovalMode | null {
  return value === "" ? null : value;
}

/**
 * Sets or unsets the provider. A model is kept only when the new provider offers it: a model
 * cannot outlive its provider.
 */
export function withProvider(options: ChoiceOptions | null, current: AgentDefault | null, provider: string | null): AgentDefault | null {
  const next: AgentDefault = { ...current };
  if (provider === null) {
    delete next.provider;
    delete next.model;
  } else {
    next.provider = provider;
    if (next.model !== undefined && modelOf(options, provider, next.model) === undefined) delete next.model;
  }
  return normalizeDefault(next);
}

/** Sets or unsets the model, of the provider the default already names. */
export function withModel(current: AgentDefault | null, model: string | null): AgentDefault | null {
  const next: AgentDefault = { ...current };
  if (model === null) delete next.model;
  else next.model = model;
  return normalizeDefault(next);
}

/** Sets or unsets the effort. */
export function withEffort(current: AgentDefault | null, effort: Effort | null): AgentDefault | null {
  const next: AgentDefault = { ...current };
  if (effort === null) delete next.effort;
  else next.effort = effort;
  return normalizeDefault(next);
}

/** A select's value as an effort; anything else (the empty "Not set") is null. */
export function parseEffort(value: string): Effort | null {
  return EFFORTS.find((e) => e === value) ?? null;
}

/** Whether the provider is offered now; a default naming one that is not shows it unavailable. */
export function providerOffered(options: ChoiceOptions | null, id: string): boolean {
  return options === null || providerOf(options, id) !== undefined;
}

/** Whether what a default resolves to takes an effort; true while the options are not known. */
export function resolvedTakesEffort(options: ChoiceOptions | null, resolved: ResolvedChoice): boolean {
  if (options === null) return true;
  return modelOf(options, resolved.provider, resolved.model)?.takesEffort ?? false;
}

/**
 * "Anthropic · Opus 5.5 · High", as what a new conversation runs on: values, never "default" (a
 * model left to the provider by shownModel's words; an effort not set as the level the model then
 * runs at, left out when that is not known either).
 */
export function resolvedText(options: ChoiceOptions | null, resolved: ResolvedChoice): string {
  const parts = [providerLabel(options, resolved.provider), shownModel(options, resolved)];
  const effort = chipEffort(options, resolved);
  if (effort !== null) parts.push(effortLabel(effort));
  return parts.join(" · ");
}

/**
 * The effort an agent file contributes: its own, unless it names an exact model that is not
 * offered, which the resolver skips whole, effort included. Null when it sets none.
 */
export function fileEffort(options: ChoiceOptions | null, file: { model?: AgentModel; effort?: Effort }): Effort | null {
  const model = file.model;
  if (options !== null && model?.kind === "exact" && modelOf(options, model.provider, model.model) === undefined) return null;
  return file.effort ?? null;
}

/**
 * The level an agent's effort picker's "Not set" runs at, for its "Not set (high)": what the next
 * steps give (`fallback`: the agent file's effort, else the general default's), else the level the
 * model resolved runs at when none is set. While the agent's own default sets none, `resolved`
 * already is that. Null for a model that takes no effort, and when no level is known.
 */
export function inheritedEffort(
  options: ChoiceOptions | null,
  resolved: ResolvedChoice,
  own: AgentDefault | null,
  fallback: Effort | null,
): Effort | null {
  if (own?.effort === undefined) return chipEffort(options, resolved);
  return chipEffort(options, { ...resolved, effort: fallback });
}

/**
 * The level the general default's "Not set" runs at: the model it names runs at when none is set;
 * null when it names no model (each agent then resolves its own) or that model says none.
 */
export function generalInheritedEffort(options: ChoiceOptions | null, value: AgentDefault | null): Effort | null {
  if (value?.provider === undefined || value.model === undefined) return null;
  return chipEffort(options, { provider: value.provider, model: value.model, effort: null });
}
