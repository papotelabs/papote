// A clock for the settings lines that say how long ago something happened ("unreachable for
// 2 min", "Checked 3 min ago"): it moves every 30 s while its owner is drawn.

import { createSignal, onCleanup, type Accessor } from "solid-js";

/** How often the clock moves: the lines it feeds count in minutes. */
export const NOW_TICK_MS = 30_000;

/** The time now, read again every `NOW_TICK_MS` until the owner is disposed. */
export function createNow(): Accessor<number> {
  const [now, setNow] = createSignal(Date.now());
  const timer = setInterval(() => setNow(Date.now()), NOW_TICK_MS);
  onCleanup(() => { clearInterval(timer); });
  return now;
}
