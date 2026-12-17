// The agent chip's pure part (wiki: Agent protocol, The agent chip): a conversation's agent,
// provider, model and effort, how the chip names them, and what its panel offers. No store here:
// the options are loaded in choices.ts, the values come from the conversation's topic.

import type { AgentOption } from "@bindings/AgentOption";
import type { ApprovalMode } from "@bindings/ApprovalMode";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { Effort } from "@bindings/Effort";
import type { ModelOption } from "@bindings/ModelOption";
import type { ProviderOption } from "@bindings/ProviderOption";
import type { ResolvedChoice } from "@bindings/ResolvedChoice";
import { pm } from "./pameStrings";

/** What the chip shows: a conversation's four values, or the New-conversation form's. */
export interface Pame {
  agent: string;
  provider: string;
  model: string;
  effort: Effort | null;
  /**
   * When the core asks before a command (the panel's Approval entry, not part of PAME). Only an
   * open conversation has one; the New-conversation form and Home's prompt leave it out.
   */
  approvalMode?: ApprovalMode;
}

/** The only agent outside a workspace (wiki: App shell and workspace). */
export const ASSISTANT = "assistant";

/** The efforts the chip and Settings › Agents offer; `max` is the costliest. */
export const EFFORTS: readonly Effort[] = ["low", "medium", "high", "max"];

const PROVIDER_NAMES: Record<string, string> = {
  anthropic: "Anthropic",
  openai: "OpenAI",
  ollama: "Ollama",
  mistral: "Mistral",
  mammouth: "Mammouth",
  google: "Google",
  demo: "Demo",
  "claude-code": "Claude Code",
};

/** The providers known by name, each with its own dot (ui/dock/look.ts's `DOT_FILL`). */
export const KNOWN_PROVIDERS: readonly string[] = Object.keys(PROVIDER_NAMES);

/** A provider's display name: known ids by name, any other with its first letter raised. */
export function providerName(id: string): string {
  const known = Object.hasOwn(PROVIDER_NAMES, id) ? PROVIDER_NAMES[id] : undefined;
  return known ?? id.charAt(0).toUpperCase() + id.slice(1);
}

/** The class of its coloured dot (`.p-anthropic`); an unknown id gets the neutral one. */
export function providerDot(id: string): string {
  return Object.hasOwn(PROVIDER_NAMES, id) ? `p-${id}` : "p-other";
}

/** An agent's display name: its label when offered, else its name. */
export function agentLabel(name: string, agents: readonly AgentOption[] | undefined): string {
  const found = agents?.find((a) => a.name === name);
  if (found) return found.label;
  return name === ASSISTANT ? "Assistant" : name;
}

/** The agents the panel lists here: outside a workspace the Assistant alone. */
export function agentsHere(agents: readonly AgentOption[], outside: boolean): AgentOption[] {
  if (!outside) return [...agents];
  return [agents.find((a) => a.name === ASSISTANT) ?? { name: ASSISTANT, label: "Assistant" }];
}

export function providerOf(options: ChoiceOptions | null, id: string): ProviderOption | undefined {
  return options?.providers.find((p) => p.id === id);
}

export function modelOf(options: ChoiceOptions | null, provider: string, model: string): ModelOption | undefined {
  return providerOf(options, provider)?.models.find((m) => m.id === model);
}

/** A provider's display name: its label when offered, else its name from the id. */
export function providerLabel(options: ChoiceOptions | null, id: string): string {
  return providerOf(options, id)?.label ?? providerName(id);
}

/** A model's display name: its label when its provider offers it, else its id. */
export function modelLabel(options: ChoiceOptions | null, provider: string, model: string): string {
  return modelOf(options, provider, model)?.label ?? model;
}

/** Whether the provider still offers the model; true while the options are not known. */
export function modelOffered(options: ChoiceOptions | null, value: Pame): boolean {
  return options === null || modelOf(options, value.provider, value.model) !== undefined;
}

/**
 * Whether the model takes an effort: true while the options are not known, so as not to hide one;
 * false for a model its provider no longer offers, since nothing says it does.
 */
export function takesEffort(options: ChoiceOptions | null, value: Pame): boolean {
  if (options === null) return true;
  return modelOf(options, value.provider, value.model)?.takesEffort ?? false;
}

/**
 * Whether the model reads images: true while the options are not known (the server refuses
 * nothing by model, and a provider that cannot read one gets a line of text instead); false for a
 * model its provider no longer offers.
 */
export function takesImages(options: ChoiceOptions | null, value: { provider: string; model: string }): boolean {
  if (options === null) return true;
  return modelOf(options, value.provider, value.model)?.takesImages ?? false;
}

/** The chip's effort part, or null when it drops it: no effort set, or a model that takes none. */
export function chipEffort(options: ChoiceOptions | null, value: Pame): Effort | null {
  return value.effort !== null && takesEffort(options, value) ? value.effort : null;
}

/** The chip's full text, for its tooltip and accessible name. */
export function chipTitle(options: ChoiceOptions | null, value: Pame): string {
  const effort = chipEffort(options, value);
  const effortText = effort ?? pm(takesEffort(options, value) ? "chip.defaultEffort" : "chip.noEffort");
  const model = modelLabel(options, value.provider, value.model);
  return pm("chip.title", { agent: agentLabel(value.agent, options?.agents), provider: providerLabel(options, value.provider), model, effort: effortText });
}

/** The values a new conversation gets when nothing is chosen; null until the options are known. */
export function defaults(options: ChoiceOptions | null): Pame | null {
  const provider = options?.providers[0];
  if (!provider) return null;
  return { agent: ASSISTANT, provider: provider.id, model: provider.defaultModel, effort: null };
}

/**
 * A patch applied to values, as the backend applies it: a provider alone keeps the model if it
 * offers it, else takes its default model. Used by the New-conversation form, which has no
 * conversation yet to change.
 */
export function applyPatch(options: ChoiceOptions | null, value: Pame, patch: ChoicePatch): Pame {
  const next: Pame = { ...value };
  if (patch.agent !== undefined) next.agent = patch.agent;
  if (patch.provider !== undefined && patch.provider !== value.provider) {
    next.provider = patch.provider;
    const provider = providerOf(options, patch.provider);
    if (provider && !provider.models.some((m) => m.id === value.model)) next.model = provider.defaultModel;
  }
  if (patch.model !== undefined) next.model = patch.model;
  if (patch.effort !== undefined) next.effort = patch.effort;
  return next;
}

/** What differs from the defaults, as `conversation.create`'s `choice`; undefined when nothing does. */
export function diffPatch(base: Pame, value: Pame): ChoicePatch | undefined {
  const patch: ChoicePatch = {};
  if (value.agent !== base.agent) patch.agent = value.agent;
  if (value.provider !== base.provider) patch.provider = value.provider;
  // The model is named whenever the provider changes, so that it is checked against that provider.
  if (value.model !== base.model || value.provider !== base.provider) patch.model = value.model;
  if (value.effort !== base.effort) patch.effort = value.effort;
  return Object.keys(patch).length === 0 ? undefined : patch;
}

/** The values a new conversation of `agent` gets from what the backend resolved (Settings › Agents). */
export function fromResolved(agent: string, resolved: ResolvedChoice): Pame {
  return { agent, provider: resolved.provider, model: resolved.model, effort: resolved.effort };
}

/** Papote's own approval levels, in the panel's order. */
const BUILT_IN_APPROVAL = ["ask-every", "ask-large", "important-only", "never"] as const;

/** The approval modes, in the panel's order; `important-only` is a new conversation's. */
export const APPROVAL_MODES: readonly ApprovalMode[] = BUILT_IN_APPROVAL;
export const DEFAULT_APPROVAL: ApprovalMode = "important-only";

/**
 * Each mode's segment, its one-line explanation (wiki: Core tools and cards › The confirmation
 * gate) and what the chip adds when it is not the default (pameStrings.ts).
 */
export const APPROVAL: Record<string, { label: string; line: string; chip: string }> = Object.fromEntries(
  BUILT_IN_APPROVAL.map((mode) => [mode, {
    label: pm(`approval.${mode}.label`),
    line: pm(`approval.${mode}.line`),
    chip: pm(`approval.${mode}.chip`),
  }]),
);

/**
 * A level's words: Papote's four as above; a level of the person's own (the id is all this shell
 * knows of it until Settings lists them) reads as its id.
 */
export function approvalWords(mode: ApprovalMode): { label: string; line: string; chip: string } {
  // Own keys only: a level the person named `constructor` must not read Object's.
  if (Object.hasOwn(APPROVAL, mode)) {
    const words = APPROVAL[mode];
    if (words) return words;
  }
  return { label: mode, line: pm("approval.own.line"), chip: mode };
}

/** The chip's approval part, or null for the default. */
export function chipApproval(value: Pame): string | null {
  const mode = value.approvalMode;
  return mode === undefined || mode === DEFAULT_APPROVAL ? null : approvalWords(mode).chip;
}
