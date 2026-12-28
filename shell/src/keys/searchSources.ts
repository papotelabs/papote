// Each source of the header search made into rows (searchHits.ts): the commands, the Settings
// pages found (state/settingsSearch.ts), the conversations the server found (`conversation.search`)
// or, not connected, those whose title this window holds, and a provider's answer. Pure.

import type { ConversationHit } from "@bindings/ConversationHit";
import type { ConversationSearchAnswer } from "@bindings/ConversationSearchAnswer";
import type { ConversationState } from "@bindings/ConversationState";
import { isRecord } from "../api/json";
import type { SearchHit } from "../state/settingsSearch";
import { fold, matchCommands } from "./commandMatch";
import type { KeyCommandDef } from "./keymap";
import { COMMANDS, CONVERSATIONS, SETTINGS, snippetOf, type Hit } from "./searchHits";
import { RANK_ELSEWHERE, titleRank } from "./searchRank";
import type { ProviderAnswer } from "./searchResults";

/** `<owner>.<id>`: a command's key in the search. */
export const commandId = (def: KeyCommandDef): string => `${def.owner}.${def.id}`;

/**
 * The palette's commands for `query`, best title match first (then as matchCommands orders them);
 * all of them, in list order, for an empty one. `firstKey`: the key shown beside it.
 */
export function commandHits(items: readonly { def: KeyCommandDef }[], query: string, firstKey: (def: KeyCommandDef) => string | null): Hit[] {
  const ranked = matchCommands(items, query).map((m, at) => {
    const d = m.item.def;
    const t = titleRank(d.title, query);
    const hit: Hit = {
      key: `${COMMANDS}\n${commandId(d)}`, kind: COMMANDS, title: d.title, mark: t.mark ?? m.mark, rank: t.rank, detail: d.ownerName, snippet: null,
      icon: d.icon ?? null, state: null, when: null, keys: firstKey(d), secondary: false, ref: { type: "command", command: commandId(d) },
    };
    return { hit, at };
  });
  if (query.trim() !== "") ranked.sort((a, b) => a.hit.rank - b.hit.rank || a.at - b.at);
  return ranked.map((r) => r.hit);
}

/**
 * The Settings pages found, the card's title first when the page was found by one. `place` is
 * "Settings › <category>" (and the page, under a card), as the person reads where it is.
 */
export function settingsHits(found: readonly SearchHit[], query: string, place: (hit: SearchHit) => string): Hit[] {
  return found.map((f) => {
    const cardTitle = f.card?.title ?? "";
    const title = cardTitle !== "" ? cardTitle : f.entry.label;
    const t = titleRank(title, query);
    const id = `${f.entry.page ?? `plugin:${f.entry.plugin ?? ""}`}#${f.card?.anchor ?? cardTitle}`;
    return {
      key: `${SETTINGS}\n${id}`, kind: SETTINGS, title, mark: t.mark, rank: t.rank, detail: place(f), snippet: null, icon: "settings", state: null,
      when: null, keys: null, secondary: false, ref: { type: "settings", page: f.entry.page, plugin: f.entry.plugin, anchor: f.card?.anchor ?? null },
    };
  });
}

/** Who a conversation is with, when this window knows it: "rust-engineer · Claude". */
export type ConversationPeople = (id: string) => string | null;

function conversationHit(id: string, title: string, state: ConversationState, when: number, snippet: Hit["snippet"], query: string, people: ConversationPeople): Hit {
  const t = titleRank(title, query);
  return {
    key: `${CONVERSATIONS}\n${id}`, kind: CONVERSATIONS, title, mark: t.mark,
    // Found in a message and not in its title: it goes under "In the messages".
    rank: snippet !== null && t.rank === RANK_ELSEWHERE ? RANK_ELSEWHERE : Math.min(t.rank, RANK_ELSEWHERE - 1),
    detail: people(id), snippet, icon: "message-square", state, when, keys: null, secondary: false, ref: { type: "conversation", id },
  };
}

/** The server's hits, in its order (best first). */
export function conversationHits(results: readonly ConversationHit[], query: string, people: ConversationPeople): Hit[] {
  return results.map((r) => conversationHit(r.id, r.title, r.state, r.lastActivity, snippetOf(r.snippet), query, people));
}

/** Not connected: the conversations this window holds whose title has every word typed, latest first. */
export function localConversationHits(
  list: readonly { id: string; title: string; state: ConversationState; updatedAt: number }[],
  query: string,
  people: ConversationPeople,
): Hit[] {
  const words = fold(query.trim()).split(/\s+/).filter((w) => w !== "");
  if (words.length === 0) return [];
  return list
    .filter((c) => { const t = fold(c.title); return words.every((w) => t.includes(w)); })
    .sort((a, b) => b.updatedAt - a.updatedAt)
    .map((c) => conversationHit(c.id, c.title, c.state, c.updatedAt, null, query, people));
}

const STATES: ReadonlySet<unknown> = new Set<ConversationState>(["your-turn", "working", "needs-you", "done", "ended"]);

function readSnippet(raw: unknown): ConversationHit["snippet"] | undefined {
  if (raw === null) return null;
  if (!isRecord(raw) || typeof raw.text !== "string" || typeof raw.start !== "number" || typeof raw.end !== "number") return undefined;
  return { text: raw.text.slice(0, 1000), start: raw.start, end: raw.end };
}

/** `conversation.search`'s answer read as data, at most `limit` hits; null when it is not one. */
export function readConversationAnswer(raw: unknown, limit: number): ConversationSearchAnswer | null {
  if (!isRecord(raw) || !Array.isArray(raw.results)) return null;
  const results: ConversationHit[] = [];
  for (const r of raw.results as unknown[]) {
    if (results.length >= limit) break;
    if (!isRecord(r) || typeof r.id !== "string" || r.id === "" || typeof r.title !== "string" || !STATES.has(r.state) || typeof r.lastActivity !== "number") continue;
    const snippet = readSnippet(r.snippet ?? null);
    if (snippet === undefined || results.some((x) => x.id === r.id)) continue;
    results.push({ id: r.id, title: r.title.slice(0, 200), state: r.state as ConversationState, lastActivity: r.lastActivity, snippet });
  }
  const total = typeof raw.total === "number" && Number.isInteger(raw.total) && raw.total >= results.length ? raw.total : results.length;
  return { results, total };
}

/** A provider's results, in its own order; `icon`: the provider's, for a result that names none. */
export function resultHits(answer: ProviderAnswer, kind: string, query: string, icon: string | null): Hit[] {
  return answer.results.map((r) => {
    const t = titleRank(r.title, query);
    return {
      key: `${kind}\n${r.id}`, kind, title: r.title, mark: t.mark, rank: t.rank, detail: r.detail, snippet: null, icon: r.icon ?? icon,
      state: null, when: null, keys: r.shortcut, secondary: r.secondary, ref: { type: "result", result: r },
    };
  });
}
