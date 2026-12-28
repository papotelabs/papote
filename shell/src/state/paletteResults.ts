// What each kind of the header search found for the text (keys/kindResults.ts): the commands and
// the Settings pages (Settings' own index: ui/settings/settingsSearchIndex.ts) at once, the
// conversations and the providers from their sources (state/paletteSources.ts). Not connected,
// Papote's own commands, the conversation titles this window holds and Settings still answer.
// Also the Recent rows, and "Ask in a new conversation".

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createMemo, type Accessor } from "solid-js";
import { PAPOTE, keysOf } from "../keys/keymap";
import { localKind, remoteKind } from "../keys/kindResults";
import { COMMANDS, CONVERSATIONS, SETTINGS, kindList, type Hit, type Kind, type KindResults } from "../keys/searchHits";
import { RANK_ELSEWHERE } from "../keys/searchRank";
import { answerTotal } from "../keys/searchResults";
import { commandHits, conversationHits, localConversationHits, resultHits, settingsHits, type ConversationPeople } from "../keys/searchSources";
import { settingsSearchEntries } from "../ui/settings/settingsSearchIndex";
import { connection, knownConversation, topics } from "./client";
import { pageGates } from "./experimental";
import { keyPlace, overrides } from "./keymap";
import { conversationState, providerStates } from "./paletteSources";
import { ps } from "./paletteStrings";
import { DEFAULT_PAGE } from "./settingsCategories";
import { searchSettings, searchWords, type SearchHit } from "./settingsSearch";
import { hitOf, recentOf, type RecentEntry } from "./searchRecent";

/**
 * The Settings page each command that opens one opens (`<owner>.<id>`, shellCommands.ts): when the
 * search finds both the command and that page, it shows the command alone.
 */
const COMMAND_PAGES: Readonly<Record<string, string>> = {
  [`${PAPOTE}.settings`]: DEFAULT_PAGE,
  [`${PAPOTE}.shortcuts`]: "papote/keyboard-shortcuts",
};

const BUILT_IN = { [COMMANDS]: "kind.commands", [CONVERSATIONS]: "kind.conversations", [SETTINGS]: "kind.settings" } as const;

const connected = () => connection.status().kind === "ready";

/** The conversations this window holds of `workspace`: its list's snapshot, when it was read. */
function heldConversations(workspace: string | null): WorkspaceSnapshot["conversations"] | null {
  if (workspace === null) return null;
  return (topics.peek(`workspace/${workspace}`) as WorkspaceSnapshot | undefined)?.conversations ?? null;
}

const people: ConversationPeople = (id) => knownConversation(id)?.agent ?? null;

function placeOf(hit: SearchHit): string {
  const category = hit.entry.categoryLabel;
  return hit.card !== null && hit.card.title !== "" ? ps("settings.placeCard", { category, page: hit.entry.label }) : ps("settings.place", { category });
}

/** The Settings pages `query` finds, but a page a command found opens (that command is shown). */
function settingsFound(query: string, commands: readonly Hit[]): Hit[] {
  if (searchWords(query).length === 0) return [];
  const found = searchSettings(query, settingsSearchEntries(pageGates(), keyPlace().plugins ?? [])) ?? [];
  const opened = new Set(commands.flatMap((h) => (h.ref.type === "command" ? [COMMAND_PAGES[h.ref.command]] : [])));
  return settingsHits(found.filter((f) => f.card !== null || f.entry.page === null || !opened.has(f.entry.page)), query, placeOf);
}

/** Whether a Recent entry's subject is gone: false when it is there, or when that is not known yet. */
function gone(entry: RecentEntry, workspace: string | null): boolean {
  const ref = entry.ref;
  if (ref.type === "conversation") {
    const held = heldConversations(workspace);
    return held !== null && (held[ref.id] ?? null) === null;
  }
  return false;
}

/** Whether a Recent entry can be offered now: its command, its provider still here. */
function present(entry: RecentEntry): boolean {
  const ref = entry.ref;
  if (ref.type === "command") return keyPlace().commands.some((c) => `${c.def.owner}.${c.def.id}` === ref.command);
  if (ref.type === "result") return keyPlace().providers.some((p) => p.key === ref.result.provider);
  if (ref.type === "settings" && ref.page === null) return (keyPlace().plugins ?? []).some((p) => p.id === ref.plugin);
  return true;
}

/** The keys of the workspace's Recent entries whose subject is gone, to forget. */
export function deadRecent(workspace: string | null): string[] {
  return recentOf(workspace).filter((e) => gone(e, workspace)).map((e) => e.key);
}

export interface PaletteResults {
  kinds: Accessor<Kind[]>;
  results: Accessor<Map<string, KindResults>>;
  recent: Accessor<Hit[]>;
  ask: Accessor<Hit | null>;
}

/** What `query` finds, kept up to date. Call it in a reactive root. */
export function createPaletteResults(query: Accessor<string>): PaletteResults {
  const kinds = createMemo(() => {
    const providers = keyPlace().providers.map((p) => ({ key: p.key, title: p.provider.title, icon: p.provider.icon ?? null }));
    return kindList(providers, keyPlace().workspace !== null, (id) => ps(BUILT_IN[id]));
  });
  const commands = createMemo(() => {
    // Not connected, plugins' commands wait for the connection; Papote's own still run.
    const list = connected() ? keyPlace().commands : keyPlace().commands.filter((c) => c.def.owner === PAPOTE);
    return commandHits(list, query(), (def) => keysOf(def, overrides())[0] ?? null);
  });
  const settings = createMemo(() => settingsFound(query(), commands()));
  const results = createMemo(() => {
    const q = query();
    const workspace = keyPlace().workspace;
    const online = connected();
    const map = new Map<string, KindResults>();
    map.set(COMMANDS, localKind(COMMANDS, commands()));
    if (workspace !== null) {
      if (online) {
        map.set(CONVERSATIONS, remoteKind(CONVERSATIONS, conversationState(), q, true, (a) => ({ hits: conversationHits(a.results, q, people), total: a.total })));
      } else {
        const held = Object.values(heldConversations(workspace) ?? {}).flatMap((c) => (c ? [c] : []));
        map.set(CONVERSATIONS, localKind(CONVERSATIONS, localConversationHits(held, q, people)));
      }
    }
    const states = providerStates();
    for (const p of keyPlace().providers) {
      const state = states.find((s) => s.provider.key === p.key);
      map.set(p.key, remoteKind(p.key, state, q, online, (a) => ({ hits: resultHits(a, p.key, q, p.provider.icon ?? null), total: answerTotal(a) })));
    }
    map.set(SETTINGS, localKind(SETTINGS, settings()));
    return map;
  });
  const recent = createMemo(() => {
    const workspace = keyPlace().workspace;
    return recentOf(workspace).filter((e) => present(e) && !gone(e, workspace)).map((e) => {
      const hit = hitOf(e);
      if (e.ref.type !== "conversation") return hit;
      // A conversation as it is now: its title and its state.
      const held = heldConversations(workspace)?.[e.ref.id] ?? null;
      return held === null ? hit : { ...hit, title: held.title, state: held.state, detail: held.agent };
    });
  });
  const ask = createMemo<Hit | null>(() => {
    const q = query().trim();
    if (q === "" || keyPlace().workspace === null || !connected()) return null;
    return {
      key: "ask\n", kind: "ask", title: ps("ask", { query: q }), mark: null, rank: RANK_ELSEWHERE, detail: null, snippet: null,
      icon: "message-square", state: null, when: null, keys: null, secondary: true, ref: { type: "ask", text: q },
    };
  });
  return { kinds, results, recent, ask };
}
