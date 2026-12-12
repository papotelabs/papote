// The editor's event timings (wiki: Code editor widget, "Events"): `selection` and `scroll` at
// most every 100 ms, `change` trailing 250 ms. Each call keeps only the latest value.

export interface Throttled<T> {
  (value: T): void;
  /** Drops what waits. */
  cancel(): void;
}

/**
 * At most one call of `fn` per `ms`, always with the latest value; `leading` sends the first at
 * once, else every call waits `ms` (a trailing debounce of the burst's start).
 */
export function throttle<T>(fn: (value: T) => void, ms: number, leading: boolean): Throttled<T> {
  let timer: ReturnType<typeof setTimeout> | null = null;
  let waiting: { value: T } | null = null;
  let last = -Infinity;
  const flush = () => {
    timer = null;
    if (!waiting) return;
    const { value } = waiting;
    waiting = null;
    last = Date.now();
    fn(value);
  };
  const call = (value: T) => {
    waiting = { value };
    if (timer !== null) return;
    const wait = leading ? Math.max(0, last + ms - Date.now()) : ms;
    if (wait === 0) flush();
    else timer = setTimeout(flush, wait);
  };
  call.cancel = () => {
    if (timer !== null) clearTimeout(timer);
    timer = null;
    waiting = null;
  };
  return call;
}
