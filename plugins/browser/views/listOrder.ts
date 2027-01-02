// Which answers about the tab list the Browser tab (tab.ts) applies, when the backend may answer the
// tab family out of order (tested in test/listOrder.test.ts and test/tabRace.test.ts).
//
// - A read of the list applies only when no action on the list (activate, close, new, unshare…)
//   was pending as it started, and none started since: a read that overlapped one may have been
//   served before it, and would undo it.
// - Of overlapping actions none applies its answer: each may have been served before the other.
//   An action's answer applies only when it is the latest and the only one pending.
// - Anything dropped is never the last word: once no action is pending, the list is read again.

export interface ListOrder {
  /** An action on the list starts: its number. */
  begin(): number;
  /**
   * Action `n` ended, with an answer (`answered`) or a failure: whether its answer is the list to
   * apply. A dropped answer has the list read again once no action is pending.
   */
  end(n: number, answered: boolean): boolean;
  /** A read of the list starts: what `fresh` checks its answer against. */
  read(): ReadToken;
  /** Whether a read's answer may be applied; if not, the list is read again once no action is pending. */
  fresh(token: ReadToken): boolean;
  /** Resolves once no action on the list is pending (at once when none is). */
  idle(): Promise<void>;
}

export interface ReadToken {
  since: number;
  overlapped: boolean;
}

/** How many reads `freshRead` tries, each once the actions pending end, before it gives up. */
export const FRESH_TRIES = 5;

/**
 * Reads the list with `read` (tab.ts `refresh`) until one is applied, a read dropped for an action
 * pending tried again once it ends: `false` when the read failed, or every try was dropped.
 */
export async function freshRead(order: ListOrder, read: () => Promise<"applied" | "failed" | "dropped">): Promise<boolean> {
  for (let i = 0; i < FRESH_TRIES; i += 1) {
    await order.idle();
    const got = await read();
    if (got !== "dropped") return got === "applied";
  }
  return false;
}

/** `reread` reads the list again (tab.ts `refresh`). */
export function listOrder(reread: () => void): ListOrder {
  let started = 0;
  let pending = 0;
  let stale = false;
  let waiting: (() => void)[] = [];
  const settle = () => {
    if (pending > 0) return;
    const woken = waiting;
    waiting = [];
    for (const wake of woken) wake();
    if (!stale) return;
    stale = false;
    reread();
  };
  return {
    begin: () => {
      started += 1;
      pending += 1;
      return started;
    },
    end: (n, answered) => {
      pending = Math.max(0, pending - 1);
      const apply = answered && n === started && pending === 0;
      if (answered && !apply) stale = true;
      settle();
      return apply;
    },
    read: () => ({ since: started, overlapped: pending > 0 }),
    fresh: (token) => {
      if (!token.overlapped && token.since === started) return true;
      stale = true;
      settle();
      return false;
    },
    idle: () => (pending === 0 ? Promise.resolve() : new Promise((resolve) => { waiting.push(resolve); })),
  };
}
