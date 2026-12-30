// The header search's rows, of every kind alike (a command, a workspace, a conversation, a
// provider's result, a Settings page), and its kinds: Commands, Workspaces, Conversations and
// Settings are Papote's own; every `shell.search` provider present is one more (Files, Wiki,
// Mockups, Dashboard…), so a plugin that is not added has no kind and a new one gets its own. Pure.

import type { ConversationState } from "@bindings/ConversationState";
import type { Mark } from "./searchRank";
import type { SearchResult } from "./searchResults";

export const COMMANDS = "commands";
export const WORKSPACES = "workspaces";
export const CONVERSATIONS = "conversations";
export const SETTINGS = "settings";

/** Papote's own kinds, which its words name. */
export type OwnKind = typeof COMMANDS | typeof WORKSPACES | typeof CONVERSATIONS | typeof SETTINGS;

/** A kind of result: one chip of the search. */
export interface Kind {
  /** `commands`, `workspaces`, `conversations`, `settings`, or a provider's key (`<plugin>.<id>`). */
  id: string;
  label: string;
  icon: string | null;
}

/** What a row opens or runs. */
export type HitRef =
  | { type: "command"; command: string }
  | { type: "result"; result: SearchResult }
  | { type: "workspace"; slug: string }
  /** `workspace`: the conversation's, null outside any. */
  | { type: "conversation"; id: string; workspace: string | null }
  | { type: "settings"; page: string | null; plugin: string | null; anchor: string | null }
  | { type: "ask"; text: string }
  /** Recent's Clear, drawn in its heading: an option of the list, so the keys and screen readers reach it. */
  | { type: "clear-recent" }
  /** Retry of a kind that did not answer or failed, drawn in its note: an option, as Clear is. */
  | { type: "retry"; kind: string };

/** The part of a message that matched, with the match marked. */
export interface Snippet {
  text: string;
  start: number;
  end: number;
}

export interface Hit {
  /** `<kind>\n<id>`: unique across the search. */
  key: string;
  kind: string;
  title: string;
  mark: Mark | null;
  /** How well the title matches (searchRank.ts); `RANK_ELSEWHERE` for a row found otherwise. */
  rank: number;
  /** Where it is or who it is: a folder, a plugin, a Settings category, an agent. */
  detail: string | null;
  /** Where the query stands in `detail` (a provider's snippet), marked as the title's is. */
  detailMark?: Mark | null;
  snippet: Snippet | null;
  icon: string | null;
  /** A conversation's state, as its list shows it. */
  state: ConversationState | null;
  /** A time to show (a conversation's last activity, when a recent row was opened), in ms. */
  when: number | null;
  /** The canonical key that runs it (a command's first key, a result's shortcut). */
  keys: string | null;
  /** Never the default row (a provider's synthetic row, "Ask in a new conversation"). */
  secondary: boolean;
  ref: HitRef;
}

/** What one kind found for the query on screen. */
export type KindStatus = "ready" | "waiting" | "timeout" | "failed" | "offline" | "idle";

export interface KindResults {
  kind: string;
  status: KindStatus;
  /**
   * Its rows, in its own order (best first); while it is searched again, or when that failed, those
   * an earlier ask of the same text found.
   */
  hits: Hit[];
  /** How many match in all (its secondary rows not counted), whatever was listed; as `hits`. */
  total: number;
  /** `total` is only a lower bound: the search stopped before it read everything (shown "252+"). */
  partial?: boolean;
  /**
   * Failed in a way Retry cannot fix (a list the shell follows did not load: it is read again
   * on its own when the connection is): no Retry is offered.
   */
  noRetry?: boolean;
}

/** A snippet the server gave, kept only when its offsets hold in its text. */
export function snippetOf(raw: { text: string; start: number; end: number } | null): Snippet | null {
  if (raw === null) return null;
  const { text, start, end } = raw;
  if (!Number.isInteger(start) || !Number.isInteger(end) || start < 0 || end < start || end > text.length) return { text, start: 0, end: 0 };
  return { text, start, end };
}

/** A workspace's icon, as the app draws one. */
export const WORKSPACE_ICON = "layout-dashboard";

/** The kinds in chip order: Commands, Workspaces, Conversations, the providers (a workspace's), Settings. */
export function kindList(providers: readonly { key: string; title: string; icon: string | null }[], label: (id: OwnKind) => string): Kind[] {
  return [
    { id: COMMANDS, label: label(COMMANDS), icon: "square-terminal" },
    { id: WORKSPACES, label: label(WORKSPACES), icon: WORKSPACE_ICON },
    { id: CONVERSATIONS, label: label(CONVERSATIONS), icon: "message-square" },
    ...providers.map((p) => ({ id: p.key, label: p.title, icon: p.icon })),
    { id: SETTINGS, label: label(SETTINGS), icon: "settings" },
  ];
}

/** The kind after (`by` 1) or before (-1) `current` among `ids`, wrapping; null is All, before the first. */
export function nextKind(ids: readonly string[], current: string | null, by: 1 | -1): string | null {
  const ring: (string | null)[] = [null, ...ids];
  const at = Math.max(0, ring.indexOf(current));
  return ring[(at + by + ring.length) % ring.length] ?? null;
}
