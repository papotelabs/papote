// The conversation lists, searched and filtered in the shell (wiki: App shell and workspace,
// Home; mockup generic/home.html, the list's tools): over the headers the `conversations` topic
// already holds, so no server call. The search (state/conversationQuery.ts) matches a conversation's
// title, tags, agent, model, provider and workspace, a field alone (`tag:x`) or the title as a
// pattern (`*pill*`); the chips keep the states picked, any number of them, or all; the tag picker
// keeps the conversations that carry every tag picked. Each place (a workspace, Home) has its own,
// kept across reloads (state/kept.ts), so Home's panel and its full view share them. Not in the address.

import type { Conversation } from "@bindings/Conversation";
import type { ConversationState } from "@bindings/ConversationState";
import { createSignal, untrack } from "solid-js";
import { isRecord } from "../api/patch";
import type { ConversationGroup } from "./conversationGroups";
import { keptRead } from "./kept";
import { keptPlaceStore } from "./placeKept";
import { CONVERSATION_STATES, chipState, matchesQuery, parseQuery, queryEmpty, type ChipState } from "./conversationQuery";

export { CONVERSATION_STATES, foldText, matchesWords, queryWords } from "./conversationQuery";

/** How many rows each state chip would show, and `all`, every row (an interrupted one counts in Needs you). */
export type StateCounts = Record<ChipState | "all", number>;

/** A tag the picker offers, with how many of the rows shown carry it. */
export interface TagOption {
  tag: string;
  count: number;
}

/** The most tags the picker lists: the picked ones, then those most conversations carry. */
export const MAX_TAG_OPTIONS = 200;

/** Whether the conversation's state is one of `states`; none picked: every conversation. */
export function matchesStates(c: Conversation, states: readonly ConversationState[]): boolean {
  return states.length === 0 || states.includes(chipState(c.state));
}

/** Whether the conversation carries every one of `tags`, as written; none picked: every conversation. */
export function matchesTags(c: Conversation, tags: readonly string[]): boolean {
  return tags.every((tag) => c.tags.includes(tag));
}

/** The groups' rows the search keeps, groups left empty dropped; the order kept. */
export function searchGroups(
  groups: readonly ConversationGroup[],
  query: string,
  agentLabel: (agent: string, workspace: string | null) => string,
): ConversationGroup[] {
  const q = parseQuery(query);
  if (queryEmpty(q)) return [...groups];
  return keepRows(groups, (c, g) => matchesQuery(c, q, g.name, agentLabel(c.agent, c.workspace)));
}

/** The groups' rows in one of the states picked, groups left empty dropped. */
export function filterByStates(groups: readonly ConversationGroup[], states: readonly ConversationState[]): ConversationGroup[] {
  if (states.length === 0) return [...groups];
  return keepRows(groups, (c) => matchesStates(c, states));
}

/** The groups' rows that carry every tag picked, groups left empty dropped. */
export function filterByTags(groups: readonly ConversationGroup[], tags: readonly string[]): ConversationGroup[] {
  if (tags.length === 0) return [...groups];
  return keepRows(groups, (c) => matchesTags(c, tags));
}

/**
 * Each state's count among `rows` (what the search and the tags keep, so a chip says what pressing
 * it shows). A state the shell does not know counts in `all` only.
 */
export function stateCounts(rows: readonly Conversation[]): StateCounts {
  const counts: StateCounts = { all: rows.length, "needs-you": 0, "your-turn": 0, working: 0, done: 0, ended: 0 };
  for (const c of rows) {
    const chip = chipState(c.state);
    if (CONVERSATION_STATES.includes(chip)) counts[chip] += 1;
  }
  return counts;
}

/** `states` with `state` added, or taken out when it is there, in the chips' order. */
export function toggledState(states: readonly ConversationState[], state: ConversationState): ConversationState[] {
  const had = states.includes(state);
  return CONVERSATION_STATES.filter((s) => (s === state ? !had : states.includes(s)));
}

/**
 * The tags the picker offers: those the conversations of `all` carry and the picked ones (a tag
 * since removed stays, so it can be unpicked), by name. Each counts the rows of `shown` (what the
 * search, the states and the picked tags leave) that carry it: what picking it too would show.
 */
export function tagOptions(all: readonly Conversation[], shown: readonly Conversation[], picked: readonly string[]): TagOption[] {
  const carried = new Map<string, number>(picked.map((tag) => [tag, Number.POSITIVE_INFINITY]));
  for (const c of all) for (const tag of new Set(c.tags)) carried.set(tag, (carried.get(tag) ?? 0) + 1);
  const counts = new Map<string, number>();
  for (const c of shown) for (const tag of new Set(c.tags)) counts.set(tag, (counts.get(tag) ?? 0) + 1);
  let tags = [...carried.keys()];
  if (tags.length > MAX_TAG_OPTIONS) {
    tags = tags.sort((a, b) => (carried.get(b) ?? 0) - (carried.get(a) ?? 0) || compareTags(a, b)).slice(0, MAX_TAG_OPTIONS);
  }
  return tags.sort(compareTags).map((tag) => ({ tag, count: counts.get(tag) ?? 0 }));
}

/** By name whatever the case and accents; two that differ only by those, by their characters. */
function compareTags(a: string, b: string): number {
  const byName = a.localeCompare(b, undefined, { sensitivity: "base" });
  if (byName !== 0) return byName;
  if (a === b) return 0;
  return a < b ? -1 : 1;
}

function keepRows(groups: readonly ConversationGroup[], keep: (c: Conversation, g: ConversationGroup) => boolean): ConversationGroup[] {
  const out: ConversationGroup[] = [];
  for (const g of groups) {
    const rows = g.rows.filter((c) => keep(c, g));
    if (rows.length > 0) out.push(rows.length === g.rows.length ? g : { ...g, rows });
  }
  return out;
}

/** One list's search and filters: a workspace's list, or Home's (its panel and its full view). */
export type ListFilter = ReturnType<typeof createListFilter>;

/** The chips and tags picked, as kept. */
interface KeptPicks {
  states: ConversationState[];
  tags: string[];
}

/** Picks as stored: known states, tags as strings, bounded; else undefined. */
export function readPicks(v: unknown): KeptPicks | undefined {
  if (!isRecord(v) || !Array.isArray(v.states) || !Array.isArray(v.tags)) return undefined;
  const states = v.states.filter((s): s is ConversationState => CONVERSATION_STATES.some((k) => k === s));
  const tags = v.tags.filter((t): t is string => typeof t === "string" && t.length <= 200).slice(0, MAX_TAG_OPTIONS);
  return { states, tags };
}

const NO_PICKS: KeptPicks = { states: [], tags: [] };
/** Each place's query (Home, or a workspace): a draft. */
const keptQueries = keptPlaceStore("dock.list.query", "", keptRead.text(2000), { draft: true });
/** Each place's state chips and tags picked. */
const keptPicks = keptPlaceStore<KeptPicks>("dock.list.picks", NO_PICKS, readPicks);

function createListFilter(place: string | null) {
  // Kept per place across reloads; the query restored is the one applied, with no pause.
  const kept = untrack(() => ({ query: keptQueries.get(place), picks: keptPicks.get(place) }));
  /** What the person typed, echoed at once by the field. */
  const [query, setQueryNow] = createSignal(kept.query);
  const setQuery = (q: string) => { setQueryNow(q); keptQueries.set(place, q); };
  /** The query the list is filtered by: the typed one after a pause (ListTools.tsx). */
  const [appliedQuery, applyQuery] = createSignal(kept.query);
  /** The states kept, in the chips' order; none: every state. */
  const [states, setStatesNow] = createSignal<readonly ConversationState[]>(kept.picks.states);
  /** The tags a conversation must all carry; none: every conversation. A tag no row carries any more still shows as picked, to unpick. */
  const [tags, pickTagsNow] = createSignal<readonly string[]>(kept.picks.tags);
  // A tag is written only when a conversation of this place that is not secret carries it (or it was
  // read back from storage, so it was written so): one only secret rows carry, picked from such a
  // row, filters in memory alone. Until the list is known (null), only the tags read back are written.
  const restored = new Set(kept.picks.tags);
  let allowed: ReadonlySet<string> | null = null;
  const writable = (tag: string) => restored.has(tag) || allowed?.has(tag) === true;
  const keep = () => { keptPicks.set(place, { states: [...states()], tags: tags().filter(writable) }); };
  const setStates = (next: readonly ConversationState[]) => { setStatesNow(next); keep(); };
  const pickTags = (next: readonly string[]) => { pickTagsNow(next); keep(); };
  return {
    query, setQuery, appliedQuery, applyQuery, states, tags,
    /**
     * The tags the place's conversations that are not secret carry (state/secretConversation.ts):
     * the only picked tags written to storage, besides those read back from it.
     */
    allowTags: (open: ReadonlySet<string>) => { allowed = open; },
    /** Adds the state to those kept, or takes it out. */
    toggleState: (state: ConversationState) => { setStates(toggledState(states(), state)); },
    /** Every state again (the All chip). */
    clearStates: () => { setStates([]); },
    /** The tags picked, each once. */
    setTags: (next: readonly string[]) => { pickTags([...new Set(next)]); },
    /** Picks one more tag (a click on a row's tag); nothing when it is picked already. */
    addTag: (tag: string) => { if (!tags().includes(tag)) pickTags([...tags(), tag]); },
    /** Whether the search, a state chip or a tag hides any conversation. */
    filtered: (): boolean => !queryEmpty(parseQuery(appliedQuery())) || states().length > 0 || tags().length > 0,
    /** Back to every conversation: the search emptied, no state and no tag picked. */
    clear: () => { setQuery(""); applyQuery(""); setStates([]); pickTags([]); },
  };
}

/** Each place's filter, made on first use and kept for the shell's life: a workspace's by its slug, Home's under "". */
const filters = new Map<string, ListFilter>();

/** The filter of the list of `place` (a workspace's slug; null: Home): a query typed in one place never filters another. */
export function listFilterOf(place: string | null): ListFilter {
  const filter = filters.get(place ?? "") ?? createListFilter(place);
  filters.set(place ?? "", filter);
  return filter;
}
