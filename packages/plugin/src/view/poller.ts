// A poller for one source: reads on a timer, never two reads at once, drops the answer of a read
// that was overtaken (`invalidate`), and stops while the view is hidden (reading again at once when
// it is shown). The next read is timed from the end of the last, so a slow backend is never piled on.

/** The timer functions a poller uses; tests pass fakes. */
export interface PollTimers {
  set(fn: () => void, ms: number): unknown;
  clear(handle: unknown): void;
}

/** What a poller reads and does with it. */
export interface PollerOptions<T> {
  /** Reads the source once. */
  read(): Promise<T>;
  /** An answer that still counts (not overtaken, not after `stop`). */
  onAnswer(value: T): void;
  /** A read that failed; the next one is still scheduled. Left out: the failure is dropped. */
  onError?(error: unknown): void;
  /** The wait in ms before the next read, from the end of the last; a function is asked each time. */
  everyMs: number | (() => number);
  /** Whether the view is shown; asked at each tick, and then the truth over `setVisible`. Default: what `setVisible` last said (shown). */
  isVisible?(): boolean;
  /** Timers; default `setTimeout` / `clearTimeout`. */
  timers?: PollTimers;
  /** Whether `start` reads at once (default) or waits one `everyMs` first. */
  readOnStart?: boolean;
}

/** The control of a poller. */
export interface Poller {
  /** Starts polling: reads at once (when shown), then every `everyMs`. A started poller is left as it is. */
  start(): void;
  /** Stops polling; an answer still on its way is dropped. `start` runs it again. */
  stop(): void;
  /** Reads now, even between ticks; a read running is not doubled, one more follows it. */
  refresh(): void;
  /**
   * Reads now like `refresh`, and resolves once that read's answer (or failure) was handed over; at once
   * when not started or hidden. A read overtaken or followed by another waits for the last one. Never rejects.
   */
  now(): Promise<void>;
  /** Drops the answer of a read running (the question changed) and reads again at once. */
  invalidate(): void;
  /** Tells the poller the view is shown or hidden (`onVisibilityChange`): hidden stops the timer, shown reads now. */
  setVisible(visible: boolean): void;
  /** Whether it is started. */
  readonly running: boolean;
}

const defaultTimers: PollTimers = {
  set: (fn, ms) => setTimeout(fn, ms),
  clear: (handle) => { clearTimeout(handle as ReturnType<typeof setTimeout>); },
};

/** Makes a poller; it does nothing until `start`. */
export function createPoller<T>(options: PollerOptions<T>): Poller {
  const timers = options.timers ?? defaultTimers;
  let started = false;
  let hidden = false;
  let timer: unknown = null;
  let busy = false;
  let again = false;
  let generation = 0;
  let waiters: (() => void)[] = [];
  const release = () => {
    const done = waiters;
    waiters = [];
    for (const w of done) w();
  };

  // `isVisible`, when given, is the truth; `setVisible` then only says when to act on it.
  const shown = () => (options.isVisible ? options.isVisible() : !hidden);
  const wait = () => (typeof options.everyMs === "function" ? options.everyMs() : options.everyMs);
  const unschedule = () => {
    if (timer !== null) timers.clear(timer);
    timer = null;
  };
  const schedule = () => {
    unschedule();
    if (!started || !shown()) return;
    timer = timers.set(() => { timer = null; read(); }, Math.max(0, wait()));
  };
  const finish = (mine: number, apply: () => void) => {
    if (mine !== generation || !started) return;
    busy = false;
    try {
      apply();
    } finally {
      if (again) {
        again = false;
        read();
      } else {
        schedule();
        release();
      }
    }
  };
  const read = () => {
    if (!started || !shown()) return;
    unschedule();
    if (busy) {
      again = true;
      return;
    }
    busy = true;
    const mine = generation;
    let reading: Promise<T>;
    try {
      reading = options.read();
    } catch (e) {
      reading = Promise.reject(e instanceof Error ? e : new Error(String(e)));
    }
    void reading.then(
      (value) => { finish(mine, () => { options.onAnswer(value); }); },
      (e: unknown) => { finish(mine, () => { options.onError?.(e); }); },
    );
  };

  return {
    start() {
      if (started) return;
      started = true;
      if (options.readOnStart === false) schedule();
      else read();
    },
    stop() {
      started = false;
      busy = false;
      again = false;
      generation += 1;
      unschedule();
      release();
    },
    refresh: read,
    now() {
      if (!started || !shown()) return Promise.resolve();
      return new Promise<void>((resolve) => {
        waiters.push(resolve);
        read();
      });
    },
    invalidate() {
      generation += 1;
      busy = false;
      again = false;
      read();
    },
    setVisible(visible) {
      hidden = !visible;
      if (!started) return;
      if (hidden) unschedule();
      else read();
    },
    get running() {
      return started;
    },
  };
}
