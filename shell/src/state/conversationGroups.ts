// The conversations panel's list, grouped by workspace (wiki: App shell and workspace, The
// panel): the group "Outside any workspace" first, then the workspaces in the order Home lists
// them, then any workspace the list does not know yet (by its slug). Newest first in each. Pure.

import type { Conversation } from "@bindings/Conversation";
import type { Workspace } from "@bindings/Workspace";
import { ulidOf } from "./format";
import { compareText } from "./compare";

export interface ConversationGroup {
  /** The workspace's slug; null for the conversations outside any workspace. */
  slug: string | null;
  /** What the group's heading says. */
  name: string;
  rows: Conversation[];
}

export const OUTSIDE_LABEL = "Outside any workspace";

/**
 * The conversations of a snapshot's map. A deleted one is `set` to `null` there
 * (`conversation.delete`) and is absent from every list.
 */
export function presentConversations(conversations: Readonly<Record<string, Conversation | null>>): Conversation[] {
  return Object.values(conversations).filter((c): c is Conversation => c !== null);
}

/** Most recently changed first; among equals, the newest id first. */
export function byRecent(a: Conversation, b: Conversation): number {
  if (b.updatedAt !== a.updatedAt) return b.updatedAt - a.updatedAt;
  const x = ulidOf(a.id);
  const y = ulidOf(b.id);
  return compareText(y, x);
}

/** The groups that have at least one conversation, in the panel's order. */
export function groupConversations(
  conversations: Readonly<Record<string, Conversation | null>>,
  workspaces: readonly Pick<Workspace, "slug" | "name">[],
): ConversationGroup[] {
  const bySlug = new Map<string | null, Conversation[]>();
  for (const c of presentConversations(conversations)) {
    const rows = bySlug.get(c.workspace);
    if (rows) rows.push(c);
    else bySlug.set(c.workspace, [c]);
  }
  const groups: ConversationGroup[] = [];
  const take = (slug: string | null, name: string) => {
    const rows = bySlug.get(slug);
    if (!rows) return;
    bySlug.delete(slug);
    rows.sort(byRecent);
    groups.push({ slug, name, rows });
  };
  take(null, OUTSIDE_LABEL);
  for (const w of workspaces) take(w.slug, w.name);
  const unknown = [...bySlug.keys()].filter((s): s is string => s !== null).sort((a, b) => a.localeCompare(b));
  for (const slug of unknown) take(slug, slug);
  return groups;
}
