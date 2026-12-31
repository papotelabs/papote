// The bell's entries as a store (row 190): the first page of `notifications.list` when the
// connection is ready (again after each reconnect, which may have missed some), older pages on
// demand with `before`, each `notification` put in its place, the read state from
// `notifications.read` (any window) or the mark methods' answer, a needs-you's card settling
// from `notifications.settled`, and entries removed (`notifications.dismiss`, an entry opened or
// its conversation seen, Delete all; `notifications.dismissed` from any window). Both counts (unread; unread
// needs-you still waiting, the badge's red) are the server's, moved by hand only between its
// answers. Marking read and removing are shown at once and undone if the server refuses; a removed
// entry never comes back with a page that was on its way. Pure: the requests are given
// (state/notifications.ts wires the connection), so the reducers are tested without a socket.

import type { NotificationParams } from "@bindings/NotificationParams";
import type { NotificationsDismissedParams } from "@bindings/NotificationsDismissedParams";
import type { NotificationsDismissParams } from "@bindings/NotificationsDismissParams";
import type { NotificationsListParams } from "@bindings/NotificationsListParams";
import type { NotificationsListResult } from "@bindings/NotificationsListResult";
import type { NotificationsMarkAllReadParams } from "@bindings/NotificationsMarkAllReadParams";
import type { NotificationsReadParams } from "@bindings/NotificationsReadParams";
import type { NotificationsSettledParams } from "@bindings/NotificationsSettledParams";
import { batch } from "solid-js";
import { createStore, produce, unwrap } from "solid-js/store";
import { notificationOf } from "../api/notificationWire";
import { createGone } from "./bellGone";
import { clearParams, clearable, inClearScope, type ClearScope } from "./bellScope";
import { compareText } from "./compare";

export interface BellRequests {
  list(params: NotificationsListParams): Promise<NotificationsListResult>;
  markRead(ids: string[]): Promise<NotificationsReadParams>;
  /** Every entry the scope takes, those the bell has not loaded too: all of them when it is empty. */
  markAllRead(scope: NotificationsMarkAllReadParams): Promise<NotificationsReadParams>;
  /** Removes entries by id, or every entry of a conversation or of a Delete all's scope (those the bell has not loaded too). */
  dismiss(params: NotificationsDismissParams): Promise<NotificationsDismissedParams>;
}

export interface BellState {
  status: "idle" | "loading" | "ready" | "error";
  error: string | null;
  /** Newest first (ids sort by time). */
  entries: NotificationParams[];
  /** Unread entries of every workspace, the server's count. */
  unread: number;
  /** Of those, the needs-you ones whose card still waits: the server's count, the badge's red. */
  needsYou: number;
  /** Older entries are kept on the server. */
  more: boolean;
  loadingMore: boolean;
  /** A Delete all is on its way (one at a time). */
  clearing: boolean;
}

/** A page's size. */
export const BELL_PAGE = 50;

/** An unread needs-you whose card still waits: what `needsYou` counts. */
export function waitsOnYou(e: NotificationParams): boolean {
  return e.kind === "needs-you" && !e.read && e.settled === undefined;
}

/** How many of the entries `waitsOnYou`. */
function waiting(entries: Iterable<NotificationParams>): number {
  let n = 0;
  for (const e of entries) if (waitsOnYou(e)) n += 1;
  return n;
}

/** Newest first: ids are `n_<ulid>`, so they compare by time. */
function newestFirst(a: NotificationParams, b: NotificationParams): number {
  return compareText(b.id, a.id);
}

/** The entries of a page that read as entries (a malformed one is dropped, not shown broken). */
function cleanPage(list: unknown): NotificationParams[] {
  if (!Array.isArray(list)) return [];
  return list.map(notificationOf).filter((n): n is NotificationParams => n !== null);
}

/** The older of two ids, either missing. */
function older(a: string | undefined, b: string | undefined): string | undefined {
  if (a === undefined) return b;
  return b === undefined || a < b ? a : b;
}

export function createBell(requests: BellRequests, errorText: (error: unknown) => string) {
  const [state, setState] = createStore<BellState>({ status: "idle", error: null, entries: [], unread: 0, needsYou: 0, more: false, loadingMore: false, clearing: false });
  /** Bumped by each first-page load, so an older answer never overwrites a newer one. */
  let generation = 0;
  /** Ids `receive`d since the first page was asked: the page may have been built before them. */
  const arrived = new Set<string>();
  /** What was removed, so a page or a `notification` on its way does not bring it back. */
  const gone = createGone();
  /**
   * The oldest id the pages brought: the next page's cursor. Kept when the entries held are removed,
   * which would otherwise leave none to page from, or page again from a newer one.
   */
  let cursor: string | undefined;
  /** Bumped each time the counts are set from the server's (a page, a read, a settle, a removal). */
  let counted = 0;

  /** Puts entries in, by id: a known one is replaced, the others go in their place. */
  const merge = (incoming: readonly NotificationParams[]) => {
    setState(
      "entries",
      produce((list) => {
        for (const n of incoming) {
          const at = list.findIndex((e) => e.id === n.id);
          if (at >= 0) list[at] = n;
          else {
            const before = list.findIndex((e) => e.id < n.id);
            list.splice(before < 0 ? list.length : before, 0, n);
          }
        }
      }),
    );
  };

  /**
   * A page, newest first, less what was removed since it was asked, and its counts less those
   * removed entries it still counted (it was built before their removal). `oldest`: of the whole
   * page, removed ones included, for the cursor.
   */
  const sift = (page: NotificationsListResult) => {
    const all = cleanPage(page.notifications).sort(newestFirst);
    const out = all.filter((e) => gone.has(e));
    return {
      entries: out.length === 0 ? all : all.filter((e) => !gone.has(e)),
      oldest: all.at(-1)?.id,
      more: page.more,
      unread: Math.max(0, page.unread - out.filter((e) => !e.read).length),
      needsYou: Math.max(0, page.needsYou - waiting(out)),
    };
  };

  /** Older pages wait on the server, unless every entry older than `oldest` (a page's, of every entry it brought) was removed. */
  const moreAfter = (more: boolean, oldest: string | undefined): boolean => more && (oldest === undefined || !gone.removedThrough(oldest));

  /** Everything loaded was removed while older pages wait on the server: the next one, so the list is not shown empty. */
  const fill = (): void => {
    if (state.status === "ready" && state.entries.length === 0 && state.more) void loadMore();
  };

  /** The first page, again: after a reconnect the server is the truth for what was missed. */
  const load = async (): Promise<void> => {
    const mine = ++generation;
    arrived.clear();
    setState({ status: state.status === "ready" ? "ready" : "loading", error: null });
    try {
      const page = sift(await requests.list({ limit: BELL_PAGE }));
      if (mine !== generation) return;
      const { entries, oldest } = page;
      const inPage = new Set(entries.map((e) => e.id));
      batch(() => {
        // Entries older than the page that were loaded before stay; the page is the truth for the rest.
        const kept = oldest === undefined ? [] : state.entries.filter((e) => e.id < oldest);
        // One that came while the page was on its way and is not in it is newer than the page: it
        // stays, and the page's counts did not count it.
        const late = state.entries.filter((e) => arrived.has(e.id) && !inPage.has(e.id) && (oldest === undefined || e.id > oldest));
        arrived.clear();
        cursor = kept.length > 0 ? older(cursor, kept.at(-1)?.id) : oldest;
        counted += 1;
        setState({
          status: "ready",
          entries: [...late, ...entries, ...kept].sort(newestFirst),
          unread: page.unread + late.filter((e) => !e.read).length,
          needsYou: page.needsYou + waiting(late),
          more: kept.length > 0 ? state.more : moreAfter(page.more, oldest),
        });
      });
      fill();
    } catch (error) {
      if (mine !== generation) return;
      setState({ status: state.entries.length > 0 ? "ready" : "error", error: errorText(error) });
    }
  };

  /** The next page, older than the oldest entry the pages brought (held or since removed). */
  const loadMore = async (): Promise<void> => {
    const from = older(cursor, state.entries.at(-1)?.id);
    // Nothing older is left, or a Delete all of every workspace is taking it: no page to ask.
    if (state.loadingMore || !state.more || from === undefined || gone.noneOlderThan(from)) return;
    setState({ loadingMore: true, error: null });
    const since = counted;
    try {
      const page = sift(await requests.list({ before: from, limit: BELL_PAGE }));
      cursor = older(older(cursor, from), page.oldest);
      // Counts the server gave since the page was asked (a removal's answer) are newer than its.
      const counts = since === counted ? { unread: page.unread, needsYou: page.needsYou } : {};
      counted += 1;
      batch(() => {
        merge(page.entries);
        setState({ more: moreAfter(page.more, cursor), ...counts, loadingMore: false });
      });
      // Only when the page moved the cursor: an empty page with `more` would ask the same again.
      if (page.oldest !== undefined) fill();
    } catch (error) {
      setState({ loadingMore: false, error: errorText(error) });
    }
  };

  /** A `notification`: put in its place; a new unread one counts, a new waiting needs-you too. One removed is not brought back. */
  const receive = (n: NotificationParams): void => {
    if (gone.hasId(n.id) || gone.cleared(n)) return;
    gone.arrived(n);
    const known = state.entries.find((e) => e.id === n.id);
    const unreadBy = (n.read ? 0 : 1) - (known && !known.read ? 1 : 0);
    const needsBy = (waitsOnYou(n) ? 1 : 0) - (known && waitsOnYou(known) ? 1 : 0);
    arrived.add(n.id);
    batch(() => {
      merge([n]);
      if (unreadBy !== 0) setState("unread", (u) => Math.max(0, u + unreadBy));
      if (needsBy !== 0) setState("needsYou", (u) => Math.max(0, u + needsBy));
    });
  };

  /** `notifications.read`, or a mark method's answer: those ids are read, the counts are the server's. */
  const applyRead = (read: NotificationsReadParams): void => {
    const ids = new Set(read.ids);
    counted += 1;
    batch(() => {
      setState("entries", (e) => ids.has(e.id) && !e.read, "read", true);
      setState({ unread: read.unread, needsYou: read.needsYou });
    });
  };

  /** `notifications.settled`: those entries carry how their card settled (set once), the count is the server's. */
  const applySettled = (settled: NotificationsSettledParams): void => {
    const ids = new Set(settled.ids);
    counted += 1;
    batch(() => {
      setState("entries", (e) => ids.has(e.id) && e.settled === undefined, "settled", { ...settled.settled });
      setState("needsYou", settled.needsYou);
    });
  };

  /** Marks entries read, shown at once; put back unread if the server refuses. */
  const markRead = async (ids: readonly string[]): Promise<void> => {
    const wanted = new Set(ids.filter((id) => state.entries.some((e) => e.id === id && !e.read)));
    if (wanted.size === 0) return;
    const needs = waiting(state.entries.filter((e) => wanted.has(e.id)));
    batch(() => {
      setState("entries", (e) => wanted.has(e.id), "read", true);
      setState("unread", (u) => Math.max(0, u - wanted.size));
      setState("needsYou", (u) => Math.max(0, u - needs));
    });
    try {
      applyRead(await requests.markRead([...wanted]));
    } catch (error) {
      batch(() => {
        setState("entries", (e) => wanted.has(e.id), "read", false);
        setState("unread", (u) => u + wanted.size);
        setState("needsYou", (u) => u + needs);
        setState("error", errorText(error));
      });
    }
  };

  /**
   * Marks read every entry the scope takes, on the server those not loaded too; the loaded ones are
   * shown read at once and the counts follow, then take the server's answer. Refused: put back
   * unread, as markRead does, then listed again for the server's counts.
   */
  const markScope = async (scope: NotificationsMarkAllReadParams): Promise<void> => {
    const { workspace, conversation } = scope;
    const hit = (e: NotificationParams) =>
      !e.read && (workspace === undefined || e.workspace === workspace) && (conversation === undefined || e.conversation === conversation);
    const hits = state.entries.filter(hit);
    const ids = new Set(hits.map((e) => e.id));
    const needs = waiting(hits);
    const before = { unread: state.unread, needsYou: state.needsYou };
    const all = workspace === undefined && conversation === undefined;
    const after = all ? { unread: 0, needsYou: 0 } : { unread: Math.max(0, before.unread - ids.size), needsYou: Math.max(0, before.needsYou - needs) };
    batch(() => {
      setState("entries", (e) => ids.has(e.id), "read", true);
      setState(after);
    });
    try {
      applyRead(await requests.markAllRead(scope));
    } catch (error) {
      batch(() => {
        setState("entries", (e) => ids.has(e.id), "read", false);
        setState("unread", (u) => u + before.unread - after.unread);
        setState("needsYou", (u) => u + before.needsYou - after.needsYou);
      });
      // The counts of what is not loaded are the server's to give back. The error is set after
      // the reload starts, which clears the previous one.
      void load();
      setState("error", errorText(error));
    }
  };

  /** Marks every entry read, or one workspace's. */
  const markAllRead = (workspace: string | null): Promise<void> => markScope(workspace === null ? {} : { workspace });

  /** Takes the loaded entries `hit` picks out of the list, the counts following; answers copies of them, to put back. */
  const takeOut = (hit: (e: NotificationParams) => boolean): NotificationParams[] => {
    const out = state.entries.filter(hit).map((e) => ({ ...unwrap(e) }));
    if (out.length === 0) return out;
    const unreadOut = out.filter((e) => !e.read).length;
    const needsOut = waiting(out);
    batch(() => {
      setState("entries", (list) => list.filter((e) => !hit(e)));
      setState("unread", (u) => Math.max(0, u - unreadOut));
      setState("needsYou", (u) => Math.max(0, u - needsOut));
    });
    fill();
    return out;
  };

  /**
   * A refused removal: what it took comes back, but not what was removed meanwhile (by another
   * window). Its counts come back too while nothing set them since `since` (the server's counts
   * still hold the entries it refused to remove, and would count them twice); else, or with `since`
   * null, the first page is listed again for the server's counts.
   */
  const putBack = (out: readonly NotificationParams[], error: unknown, since: number | null): void => {
    const back = out.filter((e) => !gone.has(e));
    const recount = since === null || since !== counted;
    // Before the error is set: the reload clears the previous one.
    if (recount) void load();
    batch(() => {
      merge(back);
      if (!recount) {
        setState("unread", (u) => u + back.filter((e) => !e.read).length);
        setState("needsYou", (u) => u + waiting(back));
      }
      setState("error", errorText(error));
    });
  };

  /** `notifications.dismissed` (any window), or `notifications.dismiss`'s answer: those ids are gone, the counts are the server's. */
  const applyDismissed = (d: NotificationsDismissedParams): void => {
    gone.confirm(d.ids);
    const ids = new Set(d.ids);
    counted += 1;
    batch(() => {
      if (state.entries.some((e) => ids.has(e.id))) setState("entries", (list) => list.filter((e) => !ids.has(e.id)));
      setState({ unread: d.unread, needsYou: d.needsYou });
    });
    fill();
  };

  /**
   * Removes entries by id, shown at once; those the bell has not loaded are sent too (a pushed
   * notification clicked before the list came). Put back if the server refuses.
   */
  const dismiss = async (ids: readonly string[]): Promise<void> => {
    const wanted = [...new Set(ids)].filter((id) => !gone.hasId(id));
    if (wanted.length === 0) return;
    const set = new Set(wanted);
    gone.hold(wanted);
    const out = takeOut((e) => set.has(e.id));
    const since = counted;
    try {
      const d = await requests.dismiss({ ids: wanted });
      gone.confirm(wanted);
      gone.release(wanted);
      applyDismissed(d);
    } catch (error) {
      gone.release(wanted);
      putBack(out, error, since);
    }
  };

  /**
   * Removes every entry of a conversation, read or not, on the server those not loaded too; the
   * loaded ones go at once, and a page on its way meanwhile brings none of it back. Refused: put
   * back, then listed again for the server's counts. One at a time per conversation.
   */
  const dismissConversation = async (conversation: string): Promise<void> => {
    const token = gone.holdConversation(conversation);
    if (token === null) return;
    const out = takeOut((e) => e.conversation === conversation);
    const outIds = out.map((e) => e.id);
    gone.hold(outIds);
    try {
      const d = await requests.dismiss({ conversation });
      gone.confirm(outIds);
      gone.release(outIds);
      gone.releaseConversation(conversation, token);
      applyDismissed(d);
    } catch (error) {
      gone.release(outIds);
      gone.releaseConversation(conversation, token);
      // The server's counts for those it has not loaded are its own to give back.
      putBack(out, error, null);
    }
  };

  /**
   * Delete all: removes every entry the scope takes, read or not, through the newest the bell has
   * loaded (of any workspace), on the server the older ones it has not loaded too. The loaded ones
   * go at once with their counts; a page on its way brings none back, and an entry that comes
   * after the press stays (it is newer). Of every workspace, no older page is asked meanwhile, and
   * none is left after. Refused: put back, then listed again for the server's counts. One at a time.
   */
  const dismissAll = async (scope: ClearScope): Promise<void> => {
    // Everything loaded was removed while older pages wait: through the oldest the pages brought.
    const through = state.entries[0]?.id ?? cursor;
    if (through === undefined || !clearable(state, scope)) return;
    const token = gone.holdClear(through, scope);
    if (token === null) return;
    setState("clearing", true);
    const out = takeOut((e) => e.id <= through && inClearScope(scope, e));
    const outIds = out.map((e) => e.id);
    gone.hold(outIds);
    // Every entry goes: those not loaded counted too.
    if (scope.kind === "all") setState({ unread: 0, needsYou: 0 });
    const settle = () => {
      gone.release(outIds);
      gone.releaseClear(token);
      setState("clearing", false);
    };
    try {
      const d = await requests.dismiss(clearParams(scope, through));
      gone.confirm(outIds);
      if (scope.kind === "all") gone.clearedAll(through);
      batch(() => {
        settle();
        if (scope.kind === "all") setState("more", false);
        applyDismissed(d);
      });
    } catch (error) {
      settle();
      // The server's counts for those it has not loaded are its own to give back.
      putBack(out, error, null);
    }
  };

  /** The person closed the error line. */
  const clearError = (): void => { setState("error", null); };

  return { state, load, loadMore, receive, applyRead, applySettled, applyDismissed, markRead, markAllRead, dismiss, dismissConversation, dismissAll, clearError };
}

export type Bell = ReturnType<typeof createBell>;
