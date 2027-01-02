// The header search's Workspaces and Conversations kinds, from what the shell holds
// (state/paletteNames.ts: the workspace list, Home's `conversations` topic, held while the search
// is open) and, with a workspace open and connected, the server's `conversation.search` of that
// workspace: its hits (titles and messages) first, then the title matches of conversations in
// other workspaces or in none, no row twice. While a list loads its kind waits; a list that failed
// leaves its kind `failed` (its results missing, with no Retry: the list is read again on its
// own). A conversation of another workspace says where it is; one of this workspace, who it is with.

import type { Conversation } from "@bindings/Conversation";
import type { ConversationsSnapshot } from "@bindings/ConversationsSnapshot";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import type { TopicState } from "../api/topics";
import { CONVERSATIONS, WORKSPACES, type Hit, type KindResults } from "../keys/searchHits";
import { conversationHit, workspaceHit } from "../keys/searchSources";
import { workspaceNameOf } from "./agentsMenu";
import { agentsOf, choices } from "./choices";
import { connection, knownConversation, topics, workspaces } from "./client";
import { agentLabel, providerLabel } from "./pame";
import { nameRows } from "./paletteNames";
import { isSecret } from "./secretConversation";
import { ps } from "./paletteStrings";

type Held = Readonly<Record<string, Conversation | null>>;
const connected = () => connection.status().kind === "ready";

/** A workspace's name as the person reads it; its slug while the list does not hold it. */
export function workspaceName(slug: string): string {
  return workspaceNameOf(slug, workspaces.list);
}

/** Who a conversation is with: the agent's label and its provider's ("Assistant · Claude"); null when this window does not know. */
export function agentOf(id: string, workspace: string | null): string | null {
  const c = knownConversation(id);
  if (c === undefined) return null;
  return ps("with", { agent: agentLabel(c.agent, agentsOf(workspace)), provider: providerLabel(choices.options, c.provider) });
}

/** The conversations `workspace`'s own list holds, when it was read. */
function workspaceList(workspace: string | null): WorkspaceSnapshot["conversations"] | null {
  if (workspace === null) return null;
  return (topics.peek(`workspace/${workspace}`) as WorkspaceSnapshot | undefined)?.conversations ?? null;
}

/**
 * Every conversation this window holds: Home's list (`topic`, or its last snapshot not
 * connected), and the open workspace's own. Null while nothing says yet which exist.
 */
export function heldConversations(topic: TopicState<ConversationsSnapshot>, workspace: string | null): Held | null {
  const home = topic.data?.conversations ?? (topics.peek("conversations") as ConversationsSnapshot | undefined)?.conversations;
  const own = workspaceList(workspace);
  if (home === undefined && own === null) return null;
  // A secret conversation is never found: the search lists none.
  return Object.fromEntries(Object.entries({ ...own, ...home }).filter(([, c]) => !isSecret(c ?? undefined)));
}

/** The Workspaces kind: found by name, at most `limit` rows; waiting while the list loads. */
export function workspacesKind(query: string, limit: number): KindResults {
  if (query.trim() !== "" && workspaces.status === "loading") return { kind: WORKSPACES, status: "waiting", hits: [], total: 0 };
  // Not loaded: its results are missing, not "nothing found".
  if (query.trim() !== "" && workspaces.status === "error") return { kind: WORKSPACES, status: "failed", hits: [], total: 0, noRetry: true };
  const found = workspaces.status === "ready" ? nameRows(query, workspaces.list, undefined, limit) : null;
  return { kind: WORKSPACES, status: "ready", hits: found?.workspaces.map((r) => workspaceHit(r, query)) ?? [], total: found?.totals.workspaces ?? 0 };
}

/** `held` without the conversations of `workspace`: the server finds those. */
function elsewhere(held: Held, workspace: string): Held {
  return Object.fromEntries(Object.entries(held).filter(([, c]) => c?.workspace !== workspace));
}

/** The conversations of `held` whose title holds `query`, at most `limit`; `here`: the workspace open. */
function titleHits(query: string, held: Held, here: string | null, limit: number): { hits: Hit[]; total: number } {
  const found = nameRows(query, workspaces.list, held, limit);
  const hits = found.conversations.map((r) => {
    const c = held[r.id] ?? null;
    const detail = r.workspace !== null && r.workspace === here ? agentOf(r.id, here) : r.detail;
    return conversationHit({ id: r.id, title: r.title, workspace: r.workspace, state: c?.state ?? null, when: c?.updatedAt ?? null, snippet: null, detail }, query);
  });
  return { hits, total: found.totals.conversations };
}

/**
 * The Conversations kind. `server`: what `conversation.search` found in `workspace` (null when it
 * is not asked: no workspace open, or not connected). While the server is still searched, or when
 * it did not answer, the titles this window holds are found at once (mockup 4), the server's rows
 * coming under them; its status is the server's.
 */
export function conversationsKind(query: string, limit: number, topic: TopicState<ConversationsSnapshot>, workspace: string | null, server: KindResults | null): KindResults {
  const none = (status: KindResults["status"]): KindResults => ({ kind: CONVERSATIONS, status, hits: [], total: 0 });
  if (query.trim() === "") return none("ready");
  const loading = topic.status === "loading" && connected();
  // Home's list did not load: the conversations outside this workspace are missing, not "nothing
  // found"; Retry cannot read the list again (the server's own search, it can).
  const unread = topic.status === "error";
  const held = unread ? {} : heldConversations(topic, workspace) ?? {};
  if (server === null || workspace === null) {
    if (unread) return { ...none("failed"), noRetry: true };
    return loading ? none("waiting") : { kind: CONVERSATIONS, status: "ready", ...titleHits(query, held, workspace, limit) };
  }
  const status = server.status !== "ready" ? server.status : loading ? "waiting" : unread ? "failed" : "ready";
  // The server finds this workspace's conversations; until it has, their titles stand in.
  const answered = server.status === "ready" || server.hits.length > 0;
  const seen = new Set(server.hits.map((h) => h.key));
  const more = titleHits(query, answered ? elsewhere(held, workspace) : held, workspace, limit);
  const added = more.hits.filter((h) => !seen.has(h.key));
  const total = server.total + more.total - (more.hits.length - added.length);
  // The server's count a lower bound (it stopped at its reading limit): so is the sum.
  return {
    kind: CONVERSATIONS, status, hits: [...server.hits, ...added], total, partial: server.partial === true,
    ...(unread && server.status === "ready" ? { noRetry: true } : {}),
  };
}
