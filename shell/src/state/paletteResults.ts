// What each kind of the header search found for the text (keys/kindResults.ts): the commands and
// the Settings pages (Settings' own index: ui/settings/settingsSearchIndex.ts) at once, the
// workspaces and conversations from the lists the shell holds and the server
// (state/paletteNameHits.ts), the providers from their sources (state/paletteSources.ts). Not
// connected, Papote's own commands, the workspaces, the conversation titles this window holds and
// Settings still answer. Also the Recent rows, and "Ask in a new conversation".

import type { ConversationsSnapshot } from "@bindings/ConversationsSnapshot";
import { createMemo, type Accessor } from "solid-js";
import type { TopicState } from "../api/topics";
import { PAPOTE, keysOf } from "../keys/keymap";
import { localKind, remoteKind } from "../keys/kindResults";
import { SEARCH_DEFAULTS } from "../keys/paletteSearch";
import { COMMANDS, CONVERSATIONS, SETTINGS, WORKSPACES, kindList, type Hit, type Kind, type KindResults } from "../keys/searchHits";
import { RANK_ELSEWHERE } from "../keys/searchRank";
import { answerTotal } from "../keys/searchResults";
import { commandHits, conversationHits, resultHits, settingsHits } from "../keys/searchSources";
import { settingsSearchEntries } from "../ui/settings/settingsSearchIndex";
import { connection, useTopic, workspaces } from "./client";
import { pageGates } from "./experimental";
import { keyPlace, overrides } from "./keymap";
import { OUTSIDE_LABEL } from "./conversationGroups";
import { titleOrUntitled } from "./conversationStrings";
import { agentOf, conversationsKind, heldConversations, workspaceName, workspacesKind } from "./paletteNameHits";
import { conversationState, limitFor, providerStates } from "./paletteSources";
import { ps } from "./paletteStrings";
import { DEFAULT_PAGE, SETTINGS_PAGE_IDS } from "./settingsCategories";
import { searchSettings, searchWords, type SearchHit } from "./settingsSearch";
import { hitOf, recentOf, type RecentEntry } from "./searchRecent";

/**
 * The Settings page each command that opens one opens (`<owner>.<id>`, shellCommands.ts): when the
 * search finds both the command and that page, All shows the command alone; narrowed to Settings,
 * the page is listed.
 */
const COMMAND_PAGES: Readonly<Record<string, string>> = {
  [`${PAPOTE}.settings`]: DEFAULT_PAGE,
  [`${PAPOTE}.shortcuts`]: "papote/keyboard-shortcuts",
};

const OWN = { [COMMANDS]: "kind.commands", [WORKSPACES]: "kind.workspaces", [CONVERSATIONS]: "kind.conversations", [SETTINGS]: "kind.settings" } as const;

const connected = () => connection.status().kind === "ready";

function placeOf(hit: SearchHit): string {
  const category = hit.entry.categoryLabel;
  return hit.card !== null && hit.card.title !== "" ? ps("settings.placeCard", { category, page: hit.entry.label }) : ps("settings.place", { category });
}

/**
 * The Settings kind for `query`: every page found counts; `commands` (All's): a page one of them
 * opens is not listed, that command is (null: narrowed to Settings, every page is listed).
 */
export function settingsKind(query: string, commands: readonly Hit[] | null): KindResults {
  if (searchWords(query).length === 0) return localKind(SETTINGS, []);
  const found = searchSettings(query, settingsSearchEntries(pageGates(), keyPlace().plugins ?? [])) ?? [];
  const all = localKind(SETTINGS, settingsHits(found, query, placeOf));
  if (commands === null) return all;
  const opened = new Set(commands.flatMap((h) => (h.ref.type === "command" ? [COMMAND_PAGES[h.ref.command]] : [])));
  return { ...all, hits: settingsHits(found.filter((f) => f.card !== null || f.entry.page === null || !opened.has(f.entry.page)), query, placeOf) };
}

/** Whether a Recent entry's subject is gone: false when it is there, or when its list was not read. */
function gone(entry: RecentEntry, topic: TopicState<ConversationsSnapshot>, workspace: string | null): boolean {
  const ref = entry.ref;
  if (ref.type === "workspace") return workspaces.status === "ready" && !workspaces.list.some((w) => w.slug === ref.slug);
  if (ref.type !== "conversation") return false;
  if (topic.status === "ready" && topic.data !== undefined) return (topic.data.conversations[ref.id] ?? null) === null;
  // Home's list not read: the open workspace's own says for its conversations.
  const held = ref.workspace === workspace && topic.status !== "error" ? heldConversations(topic, workspace) : null;
  return held !== null && (held[ref.id] ?? null) === null;
}

/** Whether a Recent entry can be offered now: its command, its provider still here. */
function present(entry: RecentEntry): boolean {
  const ref = entry.ref;
  if (ref.type === "command") return keyPlace().commands.some((c) => `${c.def.owner}.${c.def.id}` === ref.command);
  if (ref.type === "result") return keyPlace().providers.some((p) => p.key === ref.result.provider);
  if (ref.type !== "settings") return true;
  // A plugin's page while it is added; a Papote page this build still has (another would open nothing).
  return ref.page === null ? (keyPlace().plugins ?? []).some((p) => p.id === ref.plugin) : (SETTINGS_PAGE_IDS as readonly string[]).includes(ref.page);
}

/**
 * A Recent row as its subject is now: a conversation's title (its words for one without, as found
 * by name: paletteNames.ts), state, agent, and workspace: one moved since (from Home into a
 * workspace, or between two) opens where it is now. Not held, the entry stays as it was saved.
 */
function recentHit(entry: RecentEntry, topic: TopicState<ConversationsSnapshot>, workspace: string | null): Hit {
  const hit = hitOf(entry);
  const saved = entry.ref;
  if (saved.type !== "conversation") return hit;
  const held = heldConversations(topic, workspace)?.[saved.id] ?? null;
  const ref = held === null ? saved : { ...saved, workspace: held.workspace };
  const moved = ref.workspace !== saved.workspace;
  const place = moved ? (ref.workspace === null ? OUTSIDE_LABEL : workspaceName(ref.workspace)) : hit.detail;
  const detail = ref.workspace === workspace ? agentOf(ref.id, workspace) ?? place : place;
  return held === null ? { ...hit, detail } : { ...hit, title: titleOrUntitled(held.title), state: held.state, detail, ref };
}

export interface PaletteResults {
  kinds: Accessor<Kind[]>;
  results: Accessor<Map<string, KindResults>>;
  recent: Accessor<Hit[]>;
  ask: Accessor<Hit | null>;
  /** The keys of the workspace's Recent entries whose subject is gone, to forget. */
  dead: Accessor<string[]>;
}

export interface PaletteInput {
  query: Accessor<string>;
  narrowed: Accessor<string | null>;
  /** Home's conversations are held only while the search is open. */
  open: Accessor<boolean>;
}

/** What `query` finds, kept up to date. Call it in a reactive root. */
export function createPaletteResults(input: PaletteInput): PaletteResults {
  const { query } = input;
  const topic = useTopic<ConversationsSnapshot>(() => (input.open() ? "conversations" : null));
  const kinds = createMemo(() => {
    const providers = keyPlace().providers.map((p) => ({ key: p.key, title: p.provider.title, icon: p.provider.icon ?? null }));
    return kindList(providers, (id) => ps(OWN[id]));
  });
  const commands = createMemo(() => {
    // Not connected, plugins' commands wait for the connection; Papote's own still run.
    const list = connected() ? keyPlace().commands : keyPlace().commands.filter((c) => c.def.owner === PAPOTE);
    return commandHits(list, query(), (def) => keysOf(def, overrides())[0] ?? null);
  });
  // Only All shows a command in place of the page it opens: narrowed to Settings, the command is not listed.
  const settings = createMemo(() => settingsKind(query(), input.narrowed() === null ? commands() : null));
  /** Rows listed of a kind found here: more narrowed to it. */
  const listed = (kind: string) => limitFor(kind, input.narrowed()) ?? SEARCH_DEFAULTS.limit;
  const results = createMemo(() => {
    const q = query();
    const workspace = keyPlace().workspace;
    const online = connected();
    const map = new Map<string, KindResults>();
    map.set(COMMANDS, localKind(COMMANDS, commands()));
    map.set(WORKSPACES, workspacesKind(q, listed(WORKSPACES)));
    const server = workspace !== null && online
      ? remoteKind(CONVERSATIONS, conversationState(), q, true, (a) => ({ hits: conversationHits(a.results, q, workspace, (id) => agentOf(id, workspace)), total: a.total, partial: a.partial }))
      : null;
    map.set(CONVERSATIONS, conversationsKind(q, listed(CONVERSATIONS), topic(), workspace, server));
    const states = providerStates();
    for (const p of keyPlace().providers) {
      const state = states.find((s) => s.provider.key === p.key);
      map.set(p.key, remoteKind(p.key, state, q, online, (a) => ({ hits: resultHits(a, p.key, q, p.provider.icon ?? null), total: answerTotal(a) })));
    }
    map.set(SETTINGS, settings());
    return map;
  });
  const recent = createMemo(() => {
    const workspace = keyPlace().workspace;
    return recentOf(workspace).filter((e) => present(e) && !gone(e, topic(), workspace)).map((e) => recentHit(e, topic(), workspace));
  });
  const dead = createMemo(() => {
    const workspace = keyPlace().workspace;
    return recentOf(workspace).filter((e) => gone(e, topic(), workspace)).map((e) => e.key);
  });
  const ask = createMemo<Hit | null>(() => {
    const q = query().trim();
    if (q === "" || keyPlace().workspace === null || !connected()) return null;
    return {
      key: "ask\n", kind: "ask", title: ps("ask", { query: q }), mark: null, rank: RANK_ELSEWHERE, detail: null, snippet: null,
      icon: "message-square", state: null, when: null, keys: null, secondary: true, ref: { type: "ask", text: q },
    };
  });
  return { kinds, results, recent, ask, dead };
}
