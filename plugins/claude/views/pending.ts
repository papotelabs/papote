// A plan quota still being read. The core answers `claude.status` at once with the last known plan
// and `planPending` while its reading of the plan (`claude -p /usage`, a few seconds) runs in the
// background, and waits, bounded, only when no plan is known; asking again joins that reading. So
// a view asks again by itself after each pending answer: about a second after it for the first
// QUICK_ASKS asks of a reading, so a usual reading shows soon after it ends, then every
// ASK_AGAIN_MS for a slow one. One ask at a time (the next is set only once an answer came), while
// the view is shown and running, and it gives up after about a minute. Then a known plan stays
// drawn as it is, no longer marked as being updated. Only with no plan known there, or when the
// reading it followed ends with no plan, is the quota drawn as a read that failed: the toast and
// the muted "not loaded" with Retry, as any failure. A hidden view stops asking: shown again, its
// next read (the refresher's) follows anew, its asks counted from the start again.

import type { Source } from "@papote/plugin/provider";
import type { PlanUsage } from "../shared/types.ts";

/** `quota.read`'s answer: the plan, and whether its reading still runs. */
export interface Quota {
  plan: PlanUsage | null;
  pending: boolean;
}

/** The wait before asking again, from a pending answer, for a reading's first QUICK_ASKS asks. */
export const QUICK_ASK_MS = 1_000;
/** How many asks of a reading wait QUICK_ASK_MS: a usual reading (2.5 to 3.4 s) ends within them. */
export const QUICK_ASKS = 5;
/** The wait before asking again, from a pending answer, once the quick asks are spent. */
export const ASK_AGAIN_MS = 4_000;
/** How long a reading is followed, from its first pending answer, before giving up. */
export const GIVE_UP_MS = 60_000;

/** The wait before the next ask of a reading that was asked `asked` times already. */
export const askDelay = (asked: number): number => (asked < QUICK_ASKS ? QUICK_ASK_MS : ASK_AGAIN_MS);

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
  /** The failure's words: the reading took too long with no plan known (`slow`), or ended with no plan (`empty`). */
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
  /** How many times the reading followed was asked again; its next wait follows from it. */
  let asked = 0;
  let timer: unknown = null;
  let gone = false;
  const cancel = () => {
    if (timer !== null) clock.clear(timer);
    timer = null;
  };
  /** No reading followed: the next pending answer starts a follow, its asks counted anew. */
  const unfollow = () => {
    since = null;
    asked = 0;
  };
  const askLater = () => {
    timer = clock.set(() => {
      timer = null;
      if (gone || !h.visible()) return;
      asked += 1;
      h.ask();
    }, askDelay(asked));
  };
  const failed = (reason: string): Source<Quota> => ({ state: "failed", reason });

  function seen(source: Source<Quota>): Source<Quota> {
    cancel();
    if (source.state !== "ok") {
      unfollow();
      return source;
    }
    if (source.value.pending) {
      // Hidden or gone: drawn as it is, followed anew by a read once shown.
      if (gone || !h.visible()) {
        unfollow();
        return source;
      }
      const now = clock.now();
      since ??= now;
      if (now - since >= GIVE_UP_MS) {
        unfollow();
        // A known plan stays drawn, no longer marked as being updated.
        const plan = source.value.plan;
        return plan === null ? failed(h.reasons().slow) : { state: "ok", value: { plan, pending: false } };
      }
      askLater();
      return source;
    }
    const followed = since !== null;
    unfollow();
    return followed && source.value.plan === null ? failed(h.reasons().empty) : source;
  }

  return {
    seen,
    setVisible(visible) {
      if (visible) return;
      cancel();
      unfollow();
    },
    dispose() {
      gone = true;
      cancel();
      unfollow();
    },
  };
}
