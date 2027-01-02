// The saves of one settings card or page, sent one at a time in the order they were made: a value
// committed while another save is under way waits for it, so the server ends on the newest one and
// an older answer never lands after a newer request. A save that fails does not stop the next.

import { createSignal, type Accessor } from "solid-js";

export interface SaveQueue {
  /** Runs `send` once the saves before it are over; its promise settles as `send`'s does. */
  run: <R>(send: () => Promise<R>) => Promise<R>;
  /** A save is under way or waiting. */
  busy: Accessor<boolean>;
}

export function createSaveQueue(): SaveQueue {
  const [waiting, setWaiting] = createSignal(0);
  let tail: Promise<unknown> = Promise.resolve();
  const run = <R>(send: () => Promise<R>): Promise<R> => {
    setWaiting((n) => n + 1);
    const mine = tail.then(send);
    const done = () => { setWaiting((n) => n - 1); };
    // The next save waits for this one whether it went through or not.
    tail = mine.then(done, done);
    return mine;
  };
  return { run, busy: () => waiting() > 0 };
}
