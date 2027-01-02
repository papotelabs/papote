// The agent chip panel's pure part (mockup: pame/Proposal 6): whether it opens wide, in three
// columns, or narrow, one step at a time; its agents in their groups (Recently used, then all A to
// Z) as a search leaves them; the Effort row's choices, "Auto (High)" first; the Model column's
// rows. No store here: the panel reads choices.ts and recentAgents.ts and hands them in.

import type { AgentOption } from "@bindings/AgentOption";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { Effort } from "@bindings/Effort";
import type { ProviderStatus } from "@bindings/ProviderStatus";
import { compareText } from "./compare";
import { foldText } from "./conversationQuery";
import { EFFORTS, effortLabel, modelDefaultEffort, modelOffered, providerOf, type Pame } from "./pame";
import { pm } from "./pameStrings";
import { RECENT_SHOWN } from "./recentAgents";
import { whyUnusable } from "./providerRows";
import { pt } from "./providerStrings";

/** The wide panel's width in px (three columns); its height at most. */
export const WIDE_WIDTH = 760;
export const WIDE_HEIGHT = 480;
/** The narrow panel's width at most, and its height at each step, so it never jumps. */
export const NARROW_WIDTH = 360;
export const NARROW_MIN_WIDTH = 288;
export const NARROW_HEIGHT = 400;
/** Below this window height, three short columns hold too few rows: the steps fit better. */
export const WIDE_MIN_HEIGHT = 360;
/** The room kept at each side of the panel (plugins/placement.ts's EDGE, twice). */
const EDGES = 16;

export type PanelLayout = "wide" | "narrow";

/**
 * How the panel opens: wide wherever the window has room for the three columns, else narrow, one
 * step at a time. The region the chip sits in does not count: the panel is drawn in a layer above
 * the page (Menu.tsx's Popover), so from the dock it spreads over the page beside it.
 */
export function panelLayout(view: { width: number; height: number }): PanelLayout {
  return view.width >= WIDE_WIDTH + EDGES && view.height >= WIDE_MIN_HEIGHT ? "wide" : "narrow";
}

/** The narrow panel's width in rem: 360 px at most, the window's width less the edges, never under 288 px. */
export function narrowWidthRem(viewWidth: number): number {
  return Math.max(NARROW_MIN_WIDTH, Math.min(NARROW_WIDTH, viewWidth - EDGES)) / 16;
}

/** Past this many models, the Model column has a search. */
export const MODEL_FILTER_FROM = 8;

/** A Recently used row's value: the agent's name after it, so the same agent's A to Z row stays apart. */
export const RECENT_PREFIX = "recent:";

/** The agent a row's value names. */
export function agentOfRow(value: string): string {
  return value.startsWith(RECENT_PREFIX) ? value.slice(RECENT_PREFIX.length) : value;
}

/** Whether an agent's label or name holds `query`, folded (any case, any accent). */
export function agentMatches(agent: AgentOption, query: string): boolean {
  return foldText(`${agent.label}\n${agent.name}`).includes(foldText(query.trim()));
}

/** One row of the Agent column. */
export interface AgentRow {
  value: string;
  agent: AgentOption;
  group: "recent" | "all";
}

/**
 * The Agent column's rows: with no search, up to three Recently used (those still offered, newest
 * first) when the list is longer than that, then every agent A to Z; with a search, the matches A
 * to Z, the chosen agent kept whatever the search. `selected` is the row that carries the check:
 * the chosen agent's Recently used row when it has one.
 */
export function agentRows(
  agents: readonly AgentOption[],
  recent: readonly string[],
  query: string,
  chosen: string,
): { rows: AgentRow[]; selected: string; none: boolean } {
  const sorted = [...agents].sort((a, b) => compareText(a.label, b.label) || compareText(a.name, b.name));
  const searching = query.trim() !== "";
  const all = sorted.filter((a) => !searching || a.name === chosen || agentMatches(a, query));
  const recents = searching || agents.length <= RECENT_SHOWN
    ? []
    : recent.flatMap((name) => agents.filter((a) => a.name === name)).slice(0, RECENT_SHOWN);
  const rows: AgentRow[] = [
    ...recents.map((agent): AgentRow => ({ value: `${RECENT_PREFIX}${agent.name}`, agent, group: "recent" })),
    ...all.map((agent): AgentRow => ({ value: agent.name, agent, group: "all" })),
  ];
  const selected = recents.some((a) => a.name === chosen) ? `${RECENT_PREFIX}${chosen}` : chosen;
  return { rows, selected, none: searching && !agents.some((a) => agentMatches(a, query)) };
}

/** The Effort row's value for "none set". */
export const AUTO = "auto";

/** The Effort row's choices: Auto, named by the level the model then runs at, then the four. */
export function effortChoices(options: ChoiceOptions | null, value: Pame): { value: string; label: string; detail?: string }[] {
  const level = modelDefaultEffort(options, value.provider, value.model);
  return [
    { value: AUTO, label: level === null ? pm("effort.autoUnknown") : pm("effort.auto", { effort: effortLabel(level) }), detail: pm("effort.autoDetail") },
    ...EFFORTS.map((e) => ({ value: e, label: effortLabel(e), detail: e === "max" ? pm("effort.maxHint") : undefined })),
  ];
}

/** The pressed effort: Auto for none set. */
export function effortValue(effort: Effort | null): string {
  return effort ?? AUTO;
}

/** What a pressed effort sets: `null` (none, the model's own) for Auto; undefined for a value that is none. */
export function effortOfChoice(choice: string): Effort | null | undefined {
  if (choice === AUTO) return null;
  return EFFORTS.find((e) => e === choice);
}

/** One row of the Model column. */
export interface ModelRow {
  value: string;
  label: string;
  detail?: string;
  disabled?: boolean;
}

/**
 * The chosen provider's models; first, greyed, the current model when the provider no longer offers
 * it. A search past {@link MODEL_FILTER_FROM} keeps the matches and the current model.
 */
export function modelRows(options: ChoiceOptions, value: Pame, query: string): ModelRow[] {
  const gone = !modelOffered(options, value);
  const q = foldText(query.trim());
  const rows: ModelRow[] = [
    ...(gone ? [{ value: value.model, label: value.model, detail: pm("models.notOffered"), disabled: true }] : []),
    ...(providerOf(options, value.provider)?.models ?? []).map((m) => ({ value: m.id, label: m.label, detail: m.takesEffort ? undefined : pm("chip.noEffort") })),
  ];
  return q === "" ? rows : rows.filter((r) => r.value === value.model || foldText(`${r.label}\n${r.value}`).includes(q));
}

/** Each provider not set up, with why: the "N not set up" line's tooltip and accessible description. */
export function unusableLines(rows: readonly ProviderStatus[]): { id: string; text: string }[] {
  return rows.map((r) => ({ id: r.id, text: pt("unusable.note", { provider: r.label, why: whyUnusable(r) }) }));
}
