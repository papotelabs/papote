// The header search's remote sources: each `shell.search` provider (`plugin.search`) and the
// conversations (`conversation.search`), asked through keys/paletteSearch.ts. In All every source
// is asked `SEARCH_DEFAULTS.limit` rows; narrowed to one kind, only that source is asked, with
// `SEARCH_DEFAULTS.narrowed`. A source already asked this text with as many rows is not asked
// again (Tab back to All costs nothing). Nothing is asked without a connection or a workspace.

import type { ConversationSearchAnswer } from "@bindings/ConversationSearchAnswer";
import { createSignal, untrack } from "solid-js";
import { PaletteSearch, SEARCH_DEFAULTS, searchParams, type ProviderRef, type SourceState } from "../keys/paletteSearch";
import { CONVERSATIONS } from "../keys/searchHits";
import { readAnswer, withDetail, type ProviderAnswer } from "../keys/searchResults";
import { readConversationAnswer } from "../keys/searchSources";
import { connection } from "./client";
import { keyPlace } from "./keymap";
import { currentLocale } from "./locale";

const [providers, setProviders] = createSignal<SourceState<ProviderAnswer>[]>([]);
const [conversations, setConversations] = createSignal<SourceState<ConversationSearchAnswer>[]>([]);
/** Each provider's state, for the text it was last asked. */
export const providerStates = providers;
/** The conversations' state, for the text they were last asked. */
export const conversationState = (): SourceState<ConversationSearchAnswer> | undefined => conversations()[0];

/** The address the search opened over: `context.route` of every provider call. */
let route = "";
export function setSearchRoute(at: string): void {
  route = at;
}

const timers = {
  setTimer: (fn: () => void, ms: number): unknown => setTimeout(fn, ms),
  clearTimer: (timer: unknown) => { clearTimeout(timer as ReturnType<typeof setTimeout>); },
  pauseMs: SEARCH_DEFAULTS.pauseMs,
  timeoutMs: SEARCH_DEFAULTS.timeoutMs,
};

// Skipped, and said in the console without the error's data: the search goes on without it.
const skipped = (provider: ProviderRef) => { console.warn(`Ctrl K: the search source ${provider.key} failed or answered nonsense; skipped.`); };

const providerSearch = new PaletteSearch<ProviderAnswer>({
  ...timers,
  call: (provider, params) => {
    const workspace = keyPlace().workspace;
    if (workspace === null) return Promise.reject(new Error("no workspace"));
    const entry = keyPlace().providers.find((p) => p.key === provider.key)?.provider;
    if (entry === undefined) return Promise.reject(new Error("the provider went away"));
    const ask = searchParams(workspace, { plugin: provider.plugin, id: entry.id }, params, route, currentLocale());
    return connection.request("plugin.search", ask).then((answer) => answer.value);
  },
  read: readAnswer,
  onChange: setProviders,
  onFailure: skipped,
});

/** The conversations, asked as one more source. */
export const CONVERSATION_SOURCE: ProviderRef = { key: CONVERSATIONS, plugin: "papote", title: CONVERSATIONS };

const conversationSearch = new PaletteSearch<ConversationSearchAnswer>({
  ...timers,
  call: (_source, params) => {
    const workspace = keyPlace().workspace;
    if (workspace === null) return Promise.reject(new Error("no workspace"));
    return connection.request("conversation.search", { workspace, query: params.query, limit: params.limit });
  },
  read: (raw, _seq, limit) => readConversationAnswer(raw, limit),
  onChange: setConversations,
  onFailure: skipped,
});

// A provider's late detail (`search.update`), through its plugin's events: only for an ask of its own.
connection.onPluginEvent((event) => {
  if (event.name === "search.update" && untrack(() => event.workspace === keyPlace().workspace)) providerSearch.update(event.plugin, event.data, withDetail);
});

/** How many rows `key` is asked while narrowed to `narrowed`; null: it is not asked. */
export function limitFor(key: string, narrowed: string | null): number | null {
  if (narrowed === null) return SEARCH_DEFAULTS.limit;
  return narrowed === key ? SEARCH_DEFAULTS.narrowed : null;
}

/**
 * The asks `text` needs: each source wanted (limitFor) that was not asked this text with as many
 * rows, or was only about to be (its pause cut short).
 */
export function neededAsks<A>(
  states: readonly SourceState<A>[],
  sources: readonly ProviderRef[],
  text: string,
  narrowed: string | null,
): { provider: ProviderRef; limit: number }[] {
  const q = text.trim();
  return sources.flatMap((provider) => {
    const limit = limitFor(provider.key, narrowed);
    if (limit === null) return [];
    const s = states.find((x) => x.provider.key === provider.key);
    const done = s !== undefined && s.text === q && s.limit >= limit && s.seq !== 0 && s.status !== "failed" && s.status !== "timeout";
    return done ? [] : [{ provider, limit }];
  });
}

/** Asks the sources for `text`; `immediate`: no pause (the kind changed, not the text). */
export function askSources(text: string, narrowed: string | null, immediate: boolean): void {
  const workspace = untrack(() => keyPlace().workspace);
  if (text.trim() === "" || workspace === null || untrack(connection.status).kind !== "ready") {
    stopSources();
    return;
  }
  const refs = untrack(() => keyPlace().providers.map((p) => ({ key: p.key, plugin: p.plugin.id, title: p.provider.title })));
  providerSearch.query(text, neededAsks(untrack(providers), refs, text, narrowed), immediate);
  conversationSearch.query(text, neededAsks(untrack(conversations), [CONVERSATION_SOURCE], text, narrowed), immediate);
}

/** Asks again a kind that did not answer in time or failed. */
export function retrySource(kind: string): void {
  if (kind === CONVERSATIONS) conversationSearch.retry(kind);
  else providerSearch.retry(kind);
}

/** Forgets every ask: the search closed, or the workspace changed. */
export function stopSources(): void {
  providerSearch.query("", []);
  conversationSearch.query("", []);
}
