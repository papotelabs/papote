// A running view's watchdog (wiki: Remote rendering, "Watchdog"): a `ping` every 5 s, and the
// view is stopped when it stays silent for 10 s. While the view is hidden it is pinged less often
// ("less often when hidden"): every 30 s, and stopped when one of those pings goes 10 s unanswered.

/** Watchdog values (wiki: Remote rendering, "Watchdog"; proposed there). */
export const PING_MS = 5_000;
export const PONG_TIMEOUT_MS = 10_000;
/** How often a hidden view is pinged (chosen: six of the shown rhythm's ticks). */
export const HIDDEN_PING_MS = 30_000;

export interface WatchdogDeps {
  setTimer: (fn: () => void, ms: number) => unknown;
  clearTimer: (handle: unknown) => void;
  now: () => number;
  /** Sends the view a `ping`. */
  ping: () => void;
  /** The view did not answer in time. */
  timedOut: () => void;
}

export class Watchdog {
  private timer: unknown = null;
  private lastPong = 0;
  private pingedAt = 0;
  private shown = true;

  constructor(private readonly deps: WatchdogDeps) {}

  /** Starts ticking; the view counts as having answered now. */
  start(): void {
    this.stop();
    this.lastPong = this.deps.now();
    this.pingedAt = 0;
    this.timer = this.deps.setTimer(() => { this.tick(); }, PING_MS);
  }

  stop(): void {
    if (this.timer !== null) this.deps.clearTimer(this.timer);
    this.timer = null;
  }

  pong(): void {
    this.lastPong = this.deps.now();
  }

  /**
   * The view is shown again, or hidden. Shown again, it gets a fresh 10 s: the long silence
   * between hidden pings is not a hang.
   */
  setShown(shown: boolean): void {
    if (shown === this.shown) return;
    this.shown = shown;
    if (shown) this.lastPong = Math.max(this.lastPong, this.deps.now());
  }

  private tick(): void {
    const now = this.deps.now();
    const late = this.shown
      ? now - this.lastPong > PONG_TIMEOUT_MS
      : this.pingedAt > this.lastPong && now - this.pingedAt > PONG_TIMEOUT_MS;
    if (late) {
      this.deps.timedOut();
      return;
    }
    if (!this.shown && now - this.pingedAt < HIDDEN_PING_MS) return;
    this.pingedAt = now;
    this.deps.ping();
  }
}
