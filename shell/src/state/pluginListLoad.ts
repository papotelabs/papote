// A plugin list the server answers whole and announces changes of (the sources, the remote listing,
// the update offers): the rules each read follows, held once. An older answer never replaces a
// newer one (latest.ts's `latestAnswer`); a refusal for a flag turned off empties the list
// (`noteDisabled`); a failure after a list was shown leaves it, stale until the next read.
// `watch` keeps it current while views show it: the events that read it again are listened to
// once, however many watch.

import { messageOf } from "./client";
import { noteDisabled } from "./experimental";
import { latestAnswer } from "./latest";

export type ListLoad = { status: "loading" } | { status: "ready" } | { status: "error"; message: string };

export interface ListLoadSpec<R> {
  request: () => Promise<R>;
  /** Puts an answer in the store. */
  take: (result: R) => void;
  /** Empties the store: the flag the list needs is off. */
  clear: () => void;
  setLoad: (load: ListLoad) => void;
  /** Whether to ask now; when false, `clear` instead. Always by default. */
  enabled?: () => boolean;
  /** "Loading" again until a list is shown (the first read, after a refusal). True by default. */
  loadingUntilShown?: boolean;
  /** A failure once a list is shown: `say` it (the list stays, stale), or stay `quiet`. */
  failureWhenShown: "say" | "quiet";
  /** Subscribes to what reads the list again; answers the unsubscribe. */
  listen?: (reload: () => void) => () => void;
}

export interface ListLoader {
  /** Reads the list again. */
  load: () => Promise<void>;
  /** Reads now and keeps the list current while the caller shows it; answers the caller's cleanup. */
  watch: () => () => void;
}

export function createListLoad<R>(spec: ListLoadSpec<R>): ListLoader {
  /** An older answer never replaces a newer one. */
  const latest = latestAnswer();
  /** A list was read once: a later failure leaves it shown. */
  let shown = false;
  let watchers = 0;
  let unlisten: (() => void) | null = null;

  const clear = () => {
    spec.clear();
    shown = false;
  };

  const load = async (): Promise<void> => {
    const mine = latest.take();
    if (spec.enabled && !spec.enabled()) {
      clear();
      return;
    }
    if (!shown && spec.loadingUntilShown !== false) spec.setLoad({ status: "loading" });
    try {
      const result = await spec.request();
      if (!latest.holds(mine)) return;
      spec.take(result);
      spec.setLoad({ status: "ready" });
      shown = true;
    } catch (error: unknown) {
      if (noteDisabled(error)) {
        if (latest.holds(mine)) clear();
        return;
      }
      if (!latest.holds(mine) || (shown && spec.failureWhenShown === "quiet")) return;
      spec.setLoad({ status: "error", message: messageOf(error) });
    }
  };

  const reload = () => { void load(); };

  return {
    load,
    watch: () => {
      watchers += 1;
      if (watchers === 1) unlisten = spec.listen?.(reload) ?? null;
      reload();
      return () => {
        watchers -= 1;
        if (watchers > 0) return;
        unlisten?.();
        unlisten = null;
      };
    },
  };
}
