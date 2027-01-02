// The conversation list's search, read and matched (state/conversationFilter.ts filters the list
// with it). Pure. A query is words separated by spaces:
// - a plain word is found anywhere in the title, tags, agent, model, provider or workspace;
// - `title:x`, `tag:x`, `agent:x` look in that field alone; `status:x` (or `state:x`) keeps a state,
//   `status:done,ended` one of several; `title:"two words"` holds a space;
// - a `*` (any run of characters) in a field's value makes it a pattern the whole field matches; in
//   the plain words it makes them all one pattern for the whole title.
// Every part must match. Case and accents never count. The pattern is matched by hand, never
// compiled to a regular expression, so no character of it is special but `*`: a `?` is a question
// mark, and `what?` finds the titles that hold "what?".

import type { Conversation } from "@bindings/Conversation";
import type { ConversationState } from "@bindings/ConversationState";
import { STATE_LABEL } from "./format";
import { queryTokens } from "./queryTokens";

/** A state that has a chip of its own: `interrupted` has none, it counts in Needs you's. */
export type ChipState = Exclude<ConversationState, "interrupted">;

/** Every state with a chip, in the order the list's chips show them: what waits on the person first. */
export const CONVERSATION_STATES: readonly ChipState[] = ["needs-you", "your-turn", "working", "done", "ended"];

/** The chip a state counts under: an interrupted conversation waits on the person, so in Needs you. */
export function chipState(state: ConversationState): ChipState {
  return state === "interrupted" ? "needs-you" : state;
}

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

/** Folded, and each run of spaces made one: a title as a pattern sees it. */
function foldLine(text: string): string {
  return foldText(text).replace(/\s+/gu, " ").trim();
}

/** Whether `text` is a pattern: it holds a `*`, the only wildcard. */
export function hasWildcard(text: string): boolean {
  return text.includes("*");
}

/**
 * Whether the whole of `text` matches `pattern`: `*` is any run of characters (none too), every
 * other character is itself, `?` included. Neither is folded here.
 */
export function globMatch(pattern: string, text: string): boolean {
  let pi = 0;
  let ti = 0;
  /** The last `*` passed and where in the text it stopped: where to resume when what follows fails. */
  let star = -1;
  let mark = 0;
  while (ti < text.length) {
    if (pattern[pi] === "*") {
      star = pi;
      mark = ti;
      pi += 1;
    } else if (pi < pattern.length && pattern[pi] === text[ti]) {
      pi += 1;
      ti += 1;
    } else if (star >= 0) {
      mark += 1;
      ti = mark;
      pi = star + 1;
    } else {
      return false;
    }
  }
  while (pattern[pi] === "*") pi += 1;
  return pi === pattern.length;
}

/** A field against one of the query's values: the whole field for a pattern, a part of it otherwise. */
function fieldMatches(value: string, field: string): boolean {
  return hasWildcard(value) ? globMatch(value, field) : field.includes(value);
}

/** What a query asks, each list empty when the query has no such part. */
export interface ListQuery {
  /** Plain words: each is in one of the conversation's fields. */
  words: string[];
  /** The title matches each. */
  title: string[];
  /** One of the tags matches each. */
  tags: string[];
  /** The agent's id or label matches each. */
  agents: string[];
  /** A list for each `status:`: the state is in every one (an unknown name gives an empty list). */
  states: ChipState[][];
}

const bare = (text: string): string => text.replace(/[^\p{L}\p{N}]/gu, "");

/** The states `value` names, by the start of their id or label: `needs`, `Needs-You`, `done,ended`. */
export function statesNamed(value: string): ChipState[] {
  const parts = foldText(value).split(",").map(bare).filter((part) => part !== "");
  return CONVERSATION_STATES.filter((state) => {
    const names = [bare(state), bare(foldText(STATE_LABEL[state].text))];
    if (state === "needs-you") names.push(bare(foldText(STATE_LABEL.interrupted.text)));
    return parts.some((part) => names.some((name) => name.startsWith(part)));
  });
}

/** `name:value` as `[text, name, value]`: lower-case letters, a colon, then at least one character; `null` otherwise. */
export function fieldOf(text: string): [string, string, string] | null {
  let end = 0;
  while (end < text.length && text.charAt(end) >= "a" && text.charAt(end) <= "z") end += 1;
  if (end === 0 || text.charAt(end) !== ":" || end + 1 >= text.length) return null;
  return [text, text.slice(0, end), text.slice(end + 1)];
}

/** Adds `name:value` to the query when `name` is a field and the value says something. */
function addField(q: ListQuery, name: string, value: string): boolean {
  if (name === "title") {
    const pattern = value.replace(/\s+/gu, " ").trim();
    if (pattern !== "") q.title.push(pattern);
    return pattern !== "";
  }
  if (name === "tag") {
    const tag = value.replace(/^#+/u, "");
    if (tag !== "") q.tags.push(tag);
    return tag !== "";
  }
  if (value === "") return false;
  if (name === "agent") q.agents.push(value);
  else if (name === "status" || name === "state") q.states.push(statesNamed(value));
  else return false;
  return true;
}

/** Reads a query. A word that only looks like a field (`github-org:issue-1`, `#tag:x`, `tag:`) stays a plain word. */
export function parseQuery(query: string): ListQuery {
  const q: ListQuery = { words: [], title: [], tags: [], agents: [], states: [] };
  const plain: string[] = [];
  for (const token of queryTokens(foldText(query))) {
    const quoted = token.name !== undefined;
    const field = quoted ? [token.text, token.name, token.value] : fieldOf(token.text);
    if (field !== null && addField(q, field[1] ?? "", field[2] ?? "")) continue;
    if (quoted) plain.push(...token.text.split(/\s+/u));
    else plain.push(token.text);
  }
  if (plain.some(hasWildcard)) q.title.push(plain.join(" "));
  else q.words = plain.map((w) => w.replace(/^#+/u, "")).filter((w) => w !== "");
  return q;
}

/** Whether the query asks nothing, so keeps every conversation. */
export function queryEmpty(q: ListQuery): boolean {
  return q.words.length === 0 && q.title.length === 0 && q.tags.length === 0 && q.agents.length === 0 && q.states.length === 0;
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

/** Whether the conversation passes every part of the query. */
export function matchesQuery(c: Conversation, q: ListQuery, groupName: string, agentLabel: string): boolean {
  if (!q.states.every((states) => states.includes(chipState(c.state)))) return false;
  if (!matchesWords(c, q.words, groupName, agentLabel)) return false;
  if (q.title.length > 0) {
    const title = foldLine(c.title);
    if (!q.title.every((value) => fieldMatches(value, title))) return false;
  }
  if (q.tags.length > 0) {
    const tags = c.tags.map(foldText);
    if (!q.tags.every((value) => tags.some((tag) => fieldMatches(value, tag)))) return false;
  }
  if (q.agents.length > 0) {
    const names = [foldText(c.agent), foldText(agentLabel)];
    if (!q.agents.every((value) => names.some((name) => fieldMatches(value, name)))) return false;
  }
  return true;
}
