// A plan quota still being read. The core answers `claude.status` within 11 s and says
// `planPending` while its reading of the plan (`claude -p /usage`) goes on past that, `plan` then
// the last known one or null; asking again joins that reading. So a view asks again by itself a
// few seconds after each pending answer, one ask at a time (the next is set only once an answer
// came), while it is shown and running, and gives up after about a minute. Then, or when the
// reading it followed ends with no plan, the quota is drawn as a read that failed: the toast and
// the muted "not loaded" with Retry, as any failure. A hidden view stops asking: shown again, its
// next read (the refresher's) follows anew.

import type { Source } from "@papote/plugin/provider";
import type { PlanUsage } from "../shared/types.ts";

/** `quota.read`'s answer: the plan, and whether its reading still runs. */
export interface Quota {
  plan: PlanUsage | null;
  pending: boolean;
}

/** The wait before asking again, from a pending answer. */
export const ASK_AGAIN_MS = 4_000;
/** How long a reading is followed, from its first pending answer, before giving up. */
export const GIVE_UP_MS = 60_000;

/** The timers and the time a follow uses; tests pass fakes. */
export interface FollowClock {
  set(fn: () => void, ms: number): unknown;
  clear(handle: unknown): void;
  now(): number;
}

const realClock: FollowClock = {
  set: (fn, ms) => setTimeout(fn, ms),
  clear: (handle) => { clearTimeout(handle as ReturnType<typeof setTimeout>); },
  now: () => Date.now(),
};

export interface FollowHooks {
  /** Asks for the quota again; its answer comes back through `seen`. */
  ask(): void;
  /** Whether the view is shown. */
  visible(): boolean;
  /** The failure's words: the reading took too long (`slow`), or ended with no plan (`empty`). */
  reasons(): { slow: string; empty: string };
  clock?: FollowClock;
}

export interface QuotaFollow {
  /** A quota read's answer as the view draws it; while pending, the next ask is set. */
  seen(source: Source<Quota>): Source<Quota>;
  /** Hidden: no ask again until a read while shown follows anew. */
  setVisible(visible: boolean): void;
  /** The view is gone: never ask again. */
  dispose(): void;
}

export function quotaFollow(h: FollowHooks): QuotaFollow {
  const clock = h.clock ?? realClock;
  /** When the reading followed first answered pending; null when none is followed. */
  let since: number | null = null;
  let timer: unknown = null;
  let gone = false;
  const cancel = () => {
    if (timer !== null) clock.clear(timer);
    timer = null;
  };
  const askLater = () => {
    timer = clock.set(() => {
      timer = null;
      if (!gone && h.visible()) h.ask();
    }, ASK_AGAIN_MS);
  };
  const failed = (reason: string): Source<Quota> => ({ state: "failed", reason });

  function seen(source: Source<Quota>): Source<Quota> {
    cancel();
    if (source.state !== "ok") {
      since = null;
      return source;
    }
    if (source.value.pending) {
      // Hidden or gone: drawn as it is, followed anew by a read once shown.
      if (gone || !h.visible()) {
        since = null;
        return source;
      }
      const now = clock.now();
      since ??= now;
      if (now - since >= GIVE_UP_MS) {
        since = null;
        return failed(h.reasons().slow);
      }
      askLater();
      return source;
    }
    const followed = since !== null;
    since = null;
    return followed && source.value.plan === null ? failed(h.reasons().empty) : source;
  }

  return {
    seen,
    setVisible(visible) {
      if (visible) return;
      cancel();
      since = null;
    },
    dispose() {
      gone = true;
      cancel();
      since = null;
    },
  };
}
