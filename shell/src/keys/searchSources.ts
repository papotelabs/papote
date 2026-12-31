// Each source of the header search made into rows (searchHits.ts): the commands, the Settings
// pages found (state/settingsSearch.ts), the workspaces and conversations found by name
// (state/paletteNames.ts), the conversations the server found (`conversation.search`), and a
// provider's answer. Pure.

import type { ConversationHit } from "@bindings/ConversationHit";
import type { ConversationSearchAnswer } from "@bindings/ConversationSearchAnswer";
import type { ConversationState } from "@bindings/ConversationState";
import { isRecord } from "../api/json";
import type { SearchHit } from "../state/settingsSearch";
import { matchCommands } from "./commandMatch";
import { PAPOTE, type KeyCommandDef } from "./keymap";
import { COMMANDS, CONVERSATIONS, SETTINGS, WORKSPACES, WORKSPACE_ICON, snippetOf, type Hit } from "./searchHits";
import { RANK_ELSEWHERE, firstMark, titleRank, type Mark } from "./searchRank";
import type { ProviderAnswer } from "./searchResults";

/** `<owner>.<id>`: a command's key in the search. */
export const commandId = (def: KeyCommandDef): string => `${def.owner}.${def.id}`;

/**
 * The palette's commands for `query`, best title match first (then as matchCommands orders them);
 * all of them, in list order, for an empty one. `firstKey`: the key shown beside it. A plugin's
 * command says whose it is; Papote's own need no "Papote" after them.
 */
export function commandHits(items: readonly { def: KeyCommandDef }[], query: string, firstKey: (def: KeyCommandDef) => string | null): Hit[] {
  const ranked = matchCommands(items, query).map((m, at) => {
    const d = m.item.def;
    const t = titleRank(d.title, query);
    const hit: Hit = {
      key: `${COMMANDS}\n${commandId(d)}`, kind: COMMANDS, title: d.title, mark: t.mark ?? m.mark, rank: t.rank,
      detail: d.owner === PAPOTE ? null : d.ownerName, snippet: null,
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

/** A workspace found by its name (`mark`: where the query stands in it, from paletteNames.ts). */
export function workspaceHit(row: { id: string; title: string; mark: Mark | null }, query: string): Hit {
  const t = titleRank(row.title, query);
  return {
    key: `${WORKSPACES}\n${row.id}`, kind: WORKSPACES, title: row.title, mark: t.mark ?? row.mark, rank: t.rank, detail: null, snippet: null,
    icon: WORKSPACE_ICON, state: null, when: null, keys: null, secondary: false, ref: { type: "workspace", slug: row.id },
  };
}

/** A conversation, as found by the server or by its title. */
export interface ConversationFound {
  id: string;
  title: string;
  /** Its workspace, null outside any. */
  workspace: string | null;
  state: ConversationState | null;
  when: number | null;
  snippet: Hit["snippet"];
  /** Who it is with, or (one of another workspace) where it is. */
  detail: string | null;
}

/**
 * A conversation's row. Found in a message and not in its title, it goes under "In the messages"
 * and shows the message; found by its title, it shows who it is with (mockups search/redo 2, 3).
 */
export function conversationHit(c: ConversationFound, query: string): Hit {
  const t = titleRank(c.title, query);
  const inMessage = c.snippet !== null && t.rank === RANK_ELSEWHERE;
  return {
    key: `${CONVERSATIONS}\n${c.id}`, kind: CONVERSATIONS, title: c.title, mark: t.mark,
    rank: inMessage ? RANK_ELSEWHERE : Math.min(t.rank, RANK_ELSEWHERE - 1),
    detail: c.detail, snippet: inMessage ? c.snippet : null, icon: "message-square", state: c.state, when: c.when, keys: null, secondary: false,
    ref: { type: "conversation", id: c.id, workspace: c.workspace },
  };
}

/** The server's hits of `workspace`, in its order (best first); `people`: who each is with. */
export function conversationHits(results: readonly ConversationHit[], query: string, workspace: string, people: (id: string) => string | null): Hit[] {
  return results.map((r) => conversationHit({
    id: r.id, title: r.title, workspace, state: r.state, when: r.lastActivity, snippet: snippetOf(r.snippet), detail: people(r.id),
  }, query));
}

const STATES: ReadonlySet<unknown> = new Set<ConversationState>(["your-turn", "working", "needs-you", "interrupted", "done", "ended"]);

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
  // `partial`: `total` is only a lower bound (the search stopped at its reading limit); missing, false.
  return { results, total, partial: raw.partial === true };
}

/** A provider's results, in its own order; `icon`: the provider's, for a result that names none. */
export function resultHits(answer: ProviderAnswer, kind: string, query: string, icon: string | null): Hit[] {
  return answer.results.map((r) => {
    const t = titleRank(r.title, query);
    return {
      key: `${kind}\n${r.id}`, kind, title: r.title, mark: t.mark, rank: t.rank, detail: r.detail,
      detailMark: r.detail === null ? null : firstMark(r.detail, query), snippet: null, icon: r.icon ?? icon,
      state: null, when: null, keys: r.shortcut, secondary: r.secondary, ref: { type: "result", result: r },
    };
  });
}
