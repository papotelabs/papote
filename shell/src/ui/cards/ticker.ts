// A per-second clock for a card that counts (an agent call's duration, a provider's wait), which
// runs only while the card has something to count: a long conversation keeps no timer per card
// (wiki: Frontend performance principles).

import { createEffect, createMemo, createSignal, onCleanup, type Accessor } from "solid-js";

/**
 * The time now, read again every `ms` while `active(now)` holds, and once more when it turns on.
 * `active` is given the clock's own time, so a countdown can stop itself at zero.
 */
export function createTicker(active: (now: number) => boolean, ms = 1000): Accessor<number> {
  const [now, setNow] = createSignal(Date.now());
  const on = createMemo(() => active(now()));
  createEffect(() => {
    if (!on()) return;
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), ms);
    onCleanup(() => { clearInterval(timer); });
  });
  return now;
}
