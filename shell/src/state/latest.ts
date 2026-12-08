// "The latest answer wins", for the stores that read again on each `hello` and on demand (a Try
// again, a page opening) and take changes from a save's answer or a notification: an answer to a
// request older than another request, a save or a notification is dropped, so what is shown never
// goes back. One rule for them all (choices, keymap, levels, experimental flags, general settings);
// a store of another area adopts it the same way.

export interface Latest {
  /** Starts a request: its ticket, newer than every one before. */
  take(): number;
  /** Whether the answer to `ticket` is still wanted: no request, save or notice came since. */
  holds(ticket: number): boolean;
  /** Something newer than any answer on its way came (a save's answer, a notification). */
  supersede(): void;
  /**
   * Asks `ask` and gives its answer to `apply`, or its error to `fail`, only while it is the
   * latest; an older one is dropped silently. Never rejects.
   */
  run<T>(ask: () => Promise<T>, apply: (value: T) => void, fail?: (error: unknown) => void): Promise<void>;
}

export function latestAnswer(): Latest {
  let ticket = 0;
  const take = () => ++ticket;
  const holds = (mine: number) => mine === ticket;
  return {
    take,
    holds,
    supersede: () => { ticket += 1; },
    run: async (ask, apply, fail) => {
      const mine = take();
      let value;
      try {
        value = await ask();
      } catch (error: unknown) {
        if (holds(mine)) fail?.(error);
        return;
      }
      if (holds(mine)) apply(value);
    },
  };
}
