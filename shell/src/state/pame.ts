// The agent chip's pure part (wiki: Agent protocol, The agent chip): a conversation's agent,
// provider, model and effort, how the chip names them, and what its panel offers. No store here:
// the options are loaded in choices.ts, the values come from the conversation's topic.

import type { AgentOption } from "@bindings/AgentOption";
import type { ApprovalMode } from "@bindings/ApprovalMode";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { Effort } from "@bindings/Effort";
import type { ModelOption } from "@bindings/ModelOption";
import type { OutsideSession } from "@bindings/OutsideSession";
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
  /** An open conversation's outside session: the model that ran a {@link PLAN_MODEL}. */
  outsideSession?: Pick<OutsideSession, "provider" | "model">;
}

/** The only agent outside a workspace (wiki: App shell and workspace). */
export const ASSISTANT = "assistant";

/** The efforts the chip and Settings › Agents offer; `max` is the costliest. */
export const EFFORTS: readonly Effort[] = ["low", "medium", "high", "max"];

/** An effort level as shown wherever one is (the chip, the list's row, the pickers): "High". */
export function effortLabel(effort: Effort): string {
  return pm(`effort.${effort}`);
}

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

/** The prefix of Papote's own agents' names but the Assistant's. */
const PAPOTE_PREFIX = "papote.";

/**
 * An agent's display name: its label when offered, else the core's rule for a name it gives no
 * option for (crates/papote-core/src/engine/agent_label.rs): "assistant" is "Assistant"; any other
 * name loses a leading `papote.`, its runs of `-`, `_` and `.` become one space, none at either
 * end, and its first letter is raised ("papote.agent-writer" is "Agent writer", "ts-engineer"
 * "Ts engineer"). A name of separators alone stays as it is.
 */
export function agentLabel(name: string, agents: readonly AgentOption[] | undefined): string {
  const found = agents?.find((a) => a.name === name);
  if (found) return found.label;
  if (name === ASSISTANT) return "Assistant";
  const bare = name.startsWith(PAPOTE_PREFIX) ? name.slice(PAPOTE_PREFIX.length) : name;
  const words = bare.split(/[-_.]+/).filter((w) => w !== "").join(" ");
  if (words === "") return name;
  const first = String.fromCodePoint(words.codePointAt(0) ?? 0);
  return first.toUpperCase() + words.slice(first.length);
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

/**
 * The model id that leaves the choice to the provider: Claude Code's `default` runs without
 * `--model`, on the plan's model, which only the run names (`OutsideSession.model`).
 */
export const PLAN_MODEL = "default";

/**
 * A model as shown where its value is read (the list's row, the chip): its label, and for
 * {@link PLAN_MODEL} the model that last ran it on that provider, never the word "Default"
 * (before any run, "Claude Code's plan model").
 */
export function shownModel(
  options: ChoiceOptions | null,
  value: { provider: string; model: string; outsideSession?: Pick<OutsideSession, "provider" | "model"> },
): string {
  if (value.model !== PLAN_MODEL) return modelLabel(options, value.provider, value.model);
  const session = value.outsideSession;
  const ran = session !== undefined && session.provider === value.provider ? session.model : null;
  if (ran !== null && ran !== "" && ran !== PLAN_MODEL) return modelLabel(options, value.provider, ran);
  return pm("model.plan", { provider: providerLabel(options, value.provider) });
}

/** Whether the provider still offers the model; true while the options are not known. */
export function modelOffered(options: ChoiceOptions | null, value: Pame): boolean {
  return options === null || modelOf(options, value.provider, value.model) !== undefined;
}

/**
 * Whether the model takes an effort: true while the options are not known, so as not to hide one;
 * false for a model its provider no longer offers, since nothing says it does.
 */
export function takesEffort(options: ChoiceOptions | null, value: { provider: string; model: string }): boolean {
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

/**
 * The level a model runs at when no effort is set (`ModelOption.defaultEffort`, as its provider
 * says); null when it says none, or the model is not offered.
 */
export function modelDefaultEffort(options: ChoiceOptions | null, provider: string, model: string): Effort | null {
  return modelOf(options, provider, model)?.defaultEffort ?? null;
}

/**
 * The effort in force, wherever one is shown (the chip, the list's row, Settings › Agents): the one
 * set, else the level the model runs at when none is ({@link modelDefaultEffort}), as if it had been
 * set; never the word "default". Null, and left out, for a model that takes none, and when neither
 * is known.
 */
export function chipEffort(options: ChoiceOptions | null, value: { provider: string; model: string; effort: Effort | null }): Effort | null {
  if (!takesEffort(options, value)) return null;
  return value.effort ?? modelDefaultEffort(options, value.provider, value.model);
}

/**
 * The chip's full text, for its tooltip and accessible name; the effort left out when none is known.
 * `agents`: those of the conversation's workspace (choices.ts `agentsOf`), else the global list.
 */
export function chipTitle(options: ChoiceOptions | null, value: Pame, agents: readonly AgentOption[] | undefined = options?.agents): string {
  const words = { agent: agentLabel(value.agent, agents), provider: providerLabel(options, value.provider), model: shownModel(options, value) };
  const level = chipEffort(options, value);
  const effort = level !== null ? effortLabel(level) : takesEffort(options, value) ? null : pm("chip.noEffort");
  return effort === null ? pm("chip.title", words) : pm("chip.titleEffort", { ...words, effort });
}

/**
 * An effort picker's empty option, named by the level it then runs at: "Not set (High)", as the
 * approval pickers' "Not set (Never ask)"; "Not set" alone when that level is not known.
 */
export function effortNotSetLabel(inherited: Effort | null): string {
  return inherited === null ? pm("effort.notSetUnknown") : pm("effort.notSet", { effort: effortLabel(inherited) });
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
