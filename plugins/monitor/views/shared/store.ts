// The polling core the tab's store (poller.ts) and the Dashboard panel's (panels/health/poll.ts)
// share: one SDK poller per source (it times the reads, never overlaps them and drops an overtaken
// answer), the sources wanted, pause and resume, and each answer checked into the state. A failed
// read keeps the last good answer and says why in `errors`, cleared by the next answer. What each
// store reads, how often and what it does after an answer is its `StoreSpec`.

import { createPoller, type Poller as SourcePoller } from "@papote/plugin/view";

/** A failed read: the call's error message, or null when the answer had another shape. */
export interface PollError {
  message: string | null;
}

export interface PollerDeps {
  call(handler: string, args: Record<string, unknown>): Promise<unknown>;
  setTimer(fn: () => void, ms: number): unknown;
  clearTimer(handle: unknown): void;
}

/** What a store keeps: one answer per source, and why the last read of one failed. */
export type StoreState<S extends string> = { [K in S]: unknown } & { errors: Partial<Record<S, PollError>> };

export interface StoreSpec<S extends string> {
  readonly sources: readonly S[];
  /** The handler's arguments for a read of `s`. */
  args(s: S): Record<string, unknown>;
  /** The answer as the state keeps it, or null when it has another shape. */
  check(s: S, answer: unknown): unknown;
  /** The wait before reading `s` again. */
  everyMs(s: S): number;
  /** After the state took an answer or an error of `s`. */
  changed(s: S): void;
}

export class SourceStore<S extends string> {
  private readonly polls: ReadonlyMap<S, SourcePoller>;
  private wanted = new Set<S>();
  private paused = false;
  private readonly deps: PollerDeps;
  private readonly state: StoreState<S>;
  private readonly spec: StoreSpec<S>;

  constructor(deps: PollerDeps, state: StoreState<S>, spec: StoreSpec<S>) {
    this.deps = deps;
    this.state = state;
    this.spec = spec;
    this.polls = new Map(spec.sources.map((s) => [s, this.make(s)]));
  }

  /** Polls exactly `sources` from now on; the new ones are read at once. */
  want(sources: Iterable<S>): void {
    const next = new Set(sources);
    for (const s of this.wanted) if (!next.has(s)) this.poll(s).stop();
    const added = [...next].filter((s) => !this.wanted.has(s));
    this.wanted = next;
    for (const s of added) this.poll(s).start();
  }

  /** Whether `s` is polled. */
  wants(s: S): boolean {
    return this.wanted.has(s);
  }

  /** Reads `s` again at once, dropping the answer of a read under way. */
  invalidate(s: S): void {
    this.poll(s).invalidate();
  }

  /** Reads `source` now (every wanted one when left out). */
  refresh(source?: S): void {
    for (const s of source ? [source] : [...this.wanted]) this.poll(s).refresh();
  }

  /** Stops every timer (the view is hidden). */
  pause(): void {
    this.paused = true;
    for (const p of this.polls.values()) p.setVisible(false);
  }

  /** Starts again, reading every wanted source at once. */
  resume(): void {
    if (!this.paused) return;
    this.paused = false;
    for (const p of this.polls.values()) p.setVisible(true);
  }

  dispose(): void {
    for (const p of this.polls.values()) p.stop();
  }

  private poll(s: S): SourcePoller {
    const poll = this.polls.get(s);
    if (!poll) throw new Error(`no poller for ${s}`);
    return poll;
  }

  private make(s: S): SourcePoller {
    return createPoller<unknown>({
      read: () => this.deps.call(s, this.spec.args(s)),
      onAnswer: (answer) => { this.answered(s, answer, null); },
      onError: (e) => { this.answered(s, null, e instanceof Error ? e.message : String(e)); },
      everyMs: () => this.spec.everyMs(s),
      timers: { set: (fn, ms) => this.deps.setTimer(fn, ms), clear: (handle) => { this.deps.clearTimer(handle); } },
    });
  }

  private answered(s: S, answer: unknown, failure: string | null): void {
    if (failure !== null) {
      this.state.errors[s] = { message: failure };
    } else {
      const checked = this.spec.check(s, answer);
      if (checked === null) {
        this.state.errors[s] = { message: null };
      } else {
        (this.state as Record<S, unknown>)[s] = checked;
        delete this.state.errors[s];
      }
    }
    this.spec.changed(s);
  }
}
