// One clock for every `Time` whose text will not change for a minute or more ("3 days ago"): it
// is only checked again, at most a minute apart, to catch up after a suspended computer. A list
// of 2,000 commits then runs one timer a minute, not 2,000; a time about to change keeps its own.

import { MAX_DELAY } from "./timeModel";

const waiting = new Set<() => void>();
let timer: ReturnType<typeof setInterval> | undefined;

/** Calls `wake` once at the next tick of the minute clock; answers what cancels it. */
export function atNextMinute(wake: () => void): () => void {
  waiting.add(wake);
  timer ??= setInterval(() => {
    const due = [...waiting];
    waiting.clear();
    for (const run of due) run();
    if (waiting.size === 0 && timer !== undefined) {
      clearInterval(timer);
      timer = undefined;
    }
  }, MAX_DELAY);
  return () => {
    waiting.delete(wake);
    if (waiting.size === 0 && timer !== undefined) {
      clearInterval(timer);
      timer = undefined;
    }
  };
}
