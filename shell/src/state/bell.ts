// The bell's entries as a store (row 190): the first page of `notifications.list` when the
// connection is ready (again after each reconnect, which may have missed some), older pages on
// demand with `before`, each `notification` put in its place, the read state from
// `notifications.read` (any window) or the mark methods' answer, and a needs-you's card settling
// from `notifications.settled`. Both counts (unread; unread needs-you still waiting, the badge's
// red) are the server's, moved by hand only between its answers. Marking read is shown at once
// and undone if the server refuses. Pure: the requests are given (state/notifications.ts wires
// the connection), so the reducers are tested without a socket.

import type { NotificationParams } from "@bindings/NotificationParams";
import type { NotificationsListParams } from "@bindings/NotificationsListParams";
import type { NotificationsListResult } from "@bindings/NotificationsListResult";
import type { NotificationsMarkAllReadParams } from "@bindings/NotificationsMarkAllReadParams";
import type { NotificationsReadParams } from "@bindings/NotificationsReadParams";
import type { NotificationsSettledParams } from "@bindings/NotificationsSettledParams";
import { batch } from "solid-js";
import { createStore, produce } from "solid-js/store";
import { notificationOf } from "../api/notificationWire";
import { compareText } from "./compare";

export interface BellRequests {
  list(params: NotificationsListParams): Promise<NotificationsListResult>;
  markRead(ids: string[]): Promise<NotificationsReadParams>;
  /** Every entry the scope takes, those the bell has not loaded too: all of them when it is empty. */
  markAllRead(scope: NotificationsMarkAllReadParams): Promise<NotificationsReadParams>;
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

export function createBell(requests: BellRequests, errorText: (error: unknown) => string) {
  const [state, setState] = createStore<BellState>({ status: "idle", error: null, entries: [], unread: 0, needsYou: 0, more: false, loadingMore: false });
  /** Bumped by each first-page load, so an older answer never overwrites a newer one. */
  let generation = 0;
  /** Ids `receive`d since the first page was asked: the page may have been built before them. */
  const arrived = new Set<string>();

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

  /** The first page, again: after a reconnect the server is the truth for what was missed. */
  const load = async (): Promise<void> => {
    const mine = ++generation;
    arrived.clear();
    setState({ status: state.status === "ready" ? "ready" : "loading", error: null });
    try {
      const page = await requests.list({ limit: BELL_PAGE });
      if (mine !== generation) return;
      const entries = cleanPage(page.notifications).sort(newestFirst);
      const inPage = new Set(entries.map((e) => e.id));
      const oldest = entries.at(-1)?.id;
      batch(() => {
        // Entries older than the page that were loaded before stay; the page is the truth for the rest.
        const kept = oldest === undefined ? [] : state.entries.filter((e) => e.id < oldest);
        // One that came while the page was on its way and is not in it is newer than the page: it
        // stays, and the page's counts did not count it.
        const late = state.entries.filter((e) => arrived.has(e.id) && !inPage.has(e.id) && (oldest === undefined || e.id > oldest));
        arrived.clear();
        setState({
          status: "ready",
          entries: [...late, ...entries, ...kept].sort(newestFirst),
          unread: page.unread + late.filter((e) => !e.read).length,
          needsYou: page.needsYou + waiting(late),
          more: kept.length > 0 ? state.more : page.more,
        });
      });
    } catch (error) {
      if (mine !== generation) return;
      setState({ status: state.entries.length > 0 ? "ready" : "error", error: errorText(error) });
    }
  };

  /** The next page, older than the oldest entry held. */
  const loadMore = async (): Promise<void> => {
    const oldest = state.entries.at(-1)?.id;
    if (state.loadingMore || !state.more || oldest === undefined) return;
    setState({ loadingMore: true, error: null });
    try {
      const page = await requests.list({ before: oldest, limit: BELL_PAGE });
      batch(() => {
        merge(cleanPage(page.notifications));
        setState({ more: page.more, unread: page.unread, needsYou: page.needsYou, loadingMore: false });
      });
    } catch (error) {
      setState({ loadingMore: false, error: errorText(error) });
    }
  };

  /** A `notification`: put in its place; a new unread one counts, a new waiting needs-you too. */
  const receive = (n: NotificationParams): void => {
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
    batch(() => {
      setState("entries", (e) => ids.has(e.id) && !e.read, "read", true);
      setState({ unread: read.unread, needsYou: read.needsYou });
    });
  };

  /** `notifications.settled`: those entries carry how their card settled (set once), the count is the server's. */
  const applySettled = (settled: NotificationsSettledParams): void => {
    const ids = new Set(settled.ids);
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

  /** Marks every entry of a conversation read, the older pages the bell has not loaded too. */
  const markConversationRead = (conversation: string): Promise<void> => markScope({ conversation });

  /** The person closed the error line. */
  const clearError = (): void => { setState("error", null); };

  return { state, load, loadMore, receive, applyRead, applySettled, markRead, markAllRead, markConversationRead, clearError };
}

export type Bell = ReturnType<typeof createBell>;
