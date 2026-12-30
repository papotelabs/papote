// The robot's popover in the top bar (ui/frame/Agents.tsx): the conversations that wait on the
// person (state `needs-you`) and those whose turn runs now (`working`), of the workspace on screen
// or of every workspace. Read from the headers the topics already hold (`workspace/<slug>`, which
// the workspace's page holds too, or `conversations`, Home's): no call of its own. The scope the
// person chose is kept per machine in localStorage. The rest is pure.

import type { Conversation } from "@bindings/Conversation";
import type { Workspace } from "@bindings/Workspace";
import { createSignal } from "solid-js";
import { readStored, writeStored } from "./browserStorage";
import { compareText } from "./compare";
import { presentConversations } from "./conversationGroups";
import { entryTarget, keepTab } from "./routes";

/** Whose conversations the popover lists: the workspace on screen's, or every workspace's and those outside any. */
export type AgentsScope = "workspace" | "all";

export const AGENTS_SCOPE_KEY = "papote.agents.scope";

/** A stored scope; absent or unknown: this workspace. */
export function parseScope(value: string | null): AgentsScope {
  return value === "all" ? "all" : "workspace";
}

/** The scope in force: the chosen one in a workspace; outside any (Home, Settings), every workspace. */
export function scopeIn(chosen: AgentsScope, workspace: string | null): AgentsScope {
  return workspace === null ? "all" : chosen;
}

/** The topic whose snapshot holds the scope's conversation headers. */
export function agentsTopic(scope: AgentsScope, workspace: string | null): string {
  return scope === "all" || workspace === null ? "conversations" : `workspace/${workspace}`;
}

/** What both topics' snapshots share: the headers by id, `null` for a deleted one. */
export interface AgentsSnapshot {
  conversations: Readonly<Record<string, Conversation | null>>;
}

export interface AgentsGroups {
  /** Waiting on a card or an answer from the person. */
  needsYou: Conversation[];
  /** Their turn is running. */
  working: Conversation[];
}

/**
 * The newest conversation first, by when it was created: an order that holds while a turn runs
 * (`updatedAt` moves at each step, and rows that swap under the pointer are pressed by mistake).
 */
function byCreated(a: Conversation, b: Conversation): number {
  return b.createdAt === a.createdAt ? compareText(b.id, a.id) : b.createdAt - a.createdAt;
}

/** The scope's conversations that need the person and those working; none while the headers are not known. */
export function agentsGroups(
  conversations: Readonly<Record<string, Conversation | null>> | undefined,
  scope: AgentsScope,
  workspace: string | null,
): AgentsGroups {
  const groups: AgentsGroups = { needsYou: [], working: [] };
  if (conversations === undefined) return groups;
  const own = scope === "workspace" && workspace !== null;
  for (const c of presentConversations(conversations)) {
    if (own && c.workspace !== workspace) continue;
    if (c.state === "needs-you" || c.state === "interrupted") groups.needsYou.push(c);
    else if (c.state === "working") groups.working.push(c);
  }
  groups.needsYou.sort(byCreated);
  groups.working.sort(byCreated);
  return groups;
}

/**
 * Where a row leads: the conversation's address in its workspace (Home's outside any), kept on the
 * tab shown when that workspace is the one on screen (`keepTab`), as a bell entry opens.
 * `address`: the page's path and query; `framed`: the workspace whose panel it holds.
 */
export function agentHref(c: Pick<Conversation, "id" | "workspace">, address: string, framed: string | null): string {
  const here = new URL(address, "https://papote.invalid");
  return keepTab(entryTarget(c.id, c.workspace, ""), here, framed);
}

/** A workspace's name by its slug; the slug itself while the list does not know it. */
export function workspaceNameOf(slug: string, workspaces: readonly Pick<Workspace, "slug" | "name">[]): string {
  return workspaces.find((w) => w.slug === slug)?.name ?? slug;
}

const [chosen, setChosen] = createSignal(parseScope(readStored(AGENTS_SCOPE_KEY)));

/** The scope the person chose (scopeIn says the one in force). */
export const agentsScope = chosen;

/** The person chose a scope with the popover's toggle. Kept even when storage refuses it. */
export function chooseAgentsScope(next: AgentsScope): void {
  setChosen(next);
  writeStored(AGENTS_SCOPE_KEY, next);
}
