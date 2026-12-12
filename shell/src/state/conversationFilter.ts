// Home's conversation list, searched and filtered in the shell (wiki: App shell and workspace,
// Home; mockup generic/home.html, the list's tools): over the headers the `conversations` topic
// already holds, so no server call. The search matches a conversation's title, tags, agent, model,
// provider and workspace; the chips keep one state (Needs you, Done, Ended) or all. The query and the
// chip live for the shell's life, so Home's panel and its full view share them. Not in the address.

import type { Conversation } from "@bindings/Conversation";
import { createSignal } from "solid-js";
import type { ConversationGroup } from "./conversationGroups";

/** The list's chips: every conversation, or those of one state. */
export type ConversationFilter = "all" | "needs-you" | "done" | "ended";
export const CONVERSATION_FILTERS: readonly ConversationFilter[] = ["all", "needs-you", "done", "ended"];

/** Lower case, accents and other combining marks dropped, so "resume" finds "Résumé". */
export function foldText(text: string): string {
  return text.normalize("NFKD").replace(/\p{M}/gu, "").toLocaleLowerCase();
}

/** The query's words, folded; a leading `#` is dropped, so `#diet` finds the tag `diet`. */
export function queryWords(query: string): string[] {
  return foldText(query)
    .split(/\s+/u)
    .map((w) => w.replace(/^#+/u, ""))
    .filter((w) => w !== "");
}

/**
 * Whether every word is in one of the conversation's fields: its title, tags, agent (id and the
 * label shown), model, provider, and its group's name (the workspace's, or "Outside any
 * workspace") and slug. No words: every conversation.
 */
export function matchesWords(c: Conversation, words: readonly string[], groupName: string, agentLabel: string): boolean {
  if (words.length === 0) return true;
  const haystack = foldText([c.title, ...c.tags, c.agent, agentLabel, c.model, c.provider, groupName, c.workspace ?? ""].join("\n"));
  return words.every((w) => haystack.includes(w));
}

export function matchesFilter(c: Conversation, filter: ConversationFilter): boolean {
  return filter === "all" || c.state === filter;
}

/** The groups' rows the search keeps, groups left empty dropped; the order kept. */
export function searchGroups(
  groups: readonly ConversationGroup[],
  query: string,
  agentLabel: (agent: string) => string,
): ConversationGroup[] {
  const words = queryWords(query);
  if (words.length === 0) return [...groups];
  return keepRows(groups, (c, g) => matchesWords(c, words, g.name, agentLabel(c.agent)));
}

/** The groups' rows of the chip's state, groups left empty dropped. */
export function filterGroups(groups: readonly ConversationGroup[], filter: ConversationFilter): ConversationGroup[] {
  if (filter === "all") return [...groups];
  return keepRows(groups, (c) => matchesFilter(c, filter));
}

/** Each chip's count among `rows` (the search's result, so a chip says what pressing it shows). */
export function filterCounts(rows: readonly Conversation[]): Record<ConversationFilter, number> {
  const counts: Record<ConversationFilter, number> = { all: rows.length, "needs-you": 0, done: 0, ended: 0 };
  for (const c of rows) {
    if (c.state === "needs-you") counts["needs-you"] += 1;
    else if (c.state === "done") counts.done += 1;
    else if (c.state === "ended") counts.ended += 1;
  }
  return counts;
}

function keepRows(groups: readonly ConversationGroup[], keep: (c: Conversation, g: ConversationGroup) => boolean): ConversationGroup[] {
  const out: ConversationGroup[] = [];
  for (const g of groups) {
    const rows = g.rows.filter((c) => keep(c, g));
    if (rows.length > 0) out.push(rows.length === g.rows.length ? g : { ...g, rows });
  }
  return out;
}

/** What the person typed, echoed at once by the field. */
const [query, setQuery] = createSignal("");
/** The query the list is filtered by: the typed one after a pause (ConversationListTools). */
const [appliedQuery, setAppliedQuery] = createSignal("");
const [filter, setFilter] = createSignal<ConversationFilter>("all");

export const listQuery = query;
export const setListQuery = setQuery;
export const listAppliedQuery = appliedQuery;
export const applyListQuery = setAppliedQuery;
export const listFilter = filter;
export const setListFilter = setFilter;

/** Whether the search or a chip hides any conversation. */
export const listFiltered = (): boolean => queryWords(appliedQuery()).length > 0 || filter() !== "all";

/** Back to every conversation: the search emptied, the chip on All. */
export function clearListFilters(): void {
  setQuery("");
  setAppliedQuery("");
  setFilter("all");
}
