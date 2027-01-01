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
}

export interface ReadToken {
  since: number;
  overlapped: boolean;
}

/** `reread` reads the list again (tab.ts `refresh`). */
export function listOrder(reread: () => void): ListOrder {
  let started = 0;
  let pending = 0;
  let stale = false;
  const settle = () => {
    if (pending > 0 || !stale) return;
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
  };
}
