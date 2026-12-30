// What the bell removed (state/bell.ts), so that nothing brings it back: a page of
// `notifications.list` answered after the removal may have been built before it, and a
// `notification` about it may still be on its way. By id, by conversation, or by Delete all (a
// scope through an id). Pure bookkeeping: the store is the bell's.

import type { NotificationParams } from "@bindings/NotificationParams";
import { inClearScope, type ClearScope } from "./bellScope";

export function createGone() {
  /** Removed for good: the server said so, to this window or another. */
  const done = new Set<string>();
  /** Removed here, the server's answer not in yet: a refusal brings them back. */
  const pending = new Set<string>();
  /**
   * Conversations whose removal is on its way, with the ids that arrived since: those are newer
   * than the removal and stay; any other entry of it, in a page the bell had not loaded, goes.
   */
  const conversations = new Map<string, Set<string>>();
  /** A Delete all on its way: the entries its scope takes, that id and older, go (one at a time). */
  let clearing: { through: string; scope: ClearScope } | null = null;
  /** Every entry this id and older was removed (a Delete all of every workspace): none is left on the server. */
  let floor: string | undefined;

  /** An id removed or being removed. */
  const hasId = (id: string): boolean => done.has(id) || pending.has(id);

  /** Taken by a Delete all, done (of every workspace) or on its way. */
  const cleared = (e: Pick<NotificationParams, "id" | "workspace">): boolean =>
    (floor !== undefined && e.id <= floor) || (clearing !== null && e.id <= clearing.through && inClearScope(clearing.scope, e));

  return {
    hasId,
    cleared,
    /** The entry is removed, or is one of a conversation or a Delete all being removed that came by no `notification` since. */
    has(e: Pick<NotificationParams, "id" | "conversation" | "workspace">): boolean {
      if (hasId(e.id) || cleared(e)) return true;
      const since = e.conversation === undefined ? undefined : conversations.get(e.conversation);
      return since !== undefined && !since.has(e.id);
    },
    /** A Delete all starts; null when one is already on its way. Its token ends it. */
    holdClear(through: string, scope: ClearScope): object | null {
      if (clearing !== null) return null;
      clearing = { through, scope };
      return clearing;
    },
    releaseClear(token: object): void {
      if (clearing === token) clearing = null;
    },
    /** Every entry `through` and older is removed for good. */
    clearedAll(through: string): void {
      if (floor === undefined || through > floor) floor = through;
    },
    /** Whether every entry `id` and older was removed for good: none is left to list. */
    removedThrough(id: string): boolean {
      return floor !== undefined && id <= floor;
    },
    /** Whether nothing older than `id` is worth listing: removed for good, or by a Delete all of every workspace on its way. */
    noneOlderThan(id: string): boolean {
      if (floor !== undefined && id <= floor) return true;
      return clearing !== null && clearing.scope.kind === "all" && id <= clearing.through;
    },
    /** Removed here, waiting for the server. */
    hold(ids: Iterable<string>): void {
      for (const id of ids) pending.add(id);
    },
    /** The server answered for them (removed or refused): no longer waiting. */
    release(ids: Iterable<string>): void {
      for (const id of ids) pending.delete(id);
    },
    /** The server removed them. */
    confirm(ids: Iterable<string>): void {
      for (const id of ids) done.add(id);
    },
    /** A conversation's removal starts; null when one is already on its way. Its token ends it. */
    holdConversation(conversation: string): Set<string> | null {
      if (conversations.has(conversation)) return null;
      const since = new Set<string>();
      conversations.set(conversation, since);
      return since;
    },
    releaseConversation(conversation: string, token: Set<string>): void {
      if (conversations.get(conversation) === token) conversations.delete(conversation);
    },
    /** A `notification` came: newer than a removal of its conversation on its way. */
    arrived(n: Pick<NotificationParams, "id" | "conversation">): void {
      if (n.conversation !== undefined) conversations.get(n.conversation)?.add(n.id);
    },
  };
}

export type Gone = ReturnType<typeof createGone>;
