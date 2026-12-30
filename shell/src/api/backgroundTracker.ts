// Declaring this connection's own background activities (backgroundWire.ts): the shell's, the
// desktop app's, and those of plugin views, which the shell declares for them. Whoever does long
// work holds a handle; the tracker keeps the server's copy in step with it and never lets the
// tray break the work:
//
// - Nothing here throws or rejects: a refused begin (a cap, no connection) shows nothing, a failed
//   update or end is dropped.
// - A change made before the server answered the begin is sent once it has; changes made faster
//   than one each UPDATE_GAP_MS are merged, the latest winning (a download's progress).
// - The server ends a connection's activities when it closes: `redeclare`, called each time the
//   connection is ready, begins again what still runs, as it stands now.
//
// The ports are the three methods; tests pass fakes.

import type { BackgroundBeginParams } from "@bindings/BackgroundBeginParams";
import type { BackgroundBeginResult } from "@bindings/BackgroundBeginResult";
import type { BackgroundEndParams } from "@bindings/BackgroundEndParams";
import type { BackgroundEstimate } from "@bindings/BackgroundEstimate";
import type { BackgroundUpdateParams } from "@bindings/BackgroundUpdateParams";
import { isRecord } from "./json";
import { RpcFailure, codes } from "./rpc";

/** The server's three methods. */
export interface BackgroundPorts {
  begin(params: BackgroundBeginParams): Promise<BackgroundBeginResult>;
  update(params: BackgroundUpdateParams): Promise<unknown>;
  end(params: BackgroundEndParams): Promise<unknown>;
}

export interface TrackerDeps {
  setTimer?: (fn: () => void, ms: number) => unknown;
  clearTimer?: (handle: unknown) => void;
  now?: () => number;
}

/** A change to a running activity: a field left out stays as it is; `null` clears it. */
export interface BackgroundChange {
  label?: string;
  detail?: string | null;
  estimate?: BackgroundEstimate | null;
  progress?: number | null;
}

/** One declared activity, held by the code doing the work. */
export interface BackgroundHandle {
  /** Changes what the tray shows of it. Nothing once ended. */
  update(change: BackgroundChange): void;
  /** Ends it. Safe to call twice. */
  end(): void;
}

/** Updates of one activity are sent at least this far apart. */
export const UPDATE_GAP_MS = 250;

/** What `call()` answered, or what it threw before answering. */
type Answer<R> = { threw: false; value: R } | { threw: true; error: unknown };

/** Runs `call` now. Only a throw before it answers is caught: a promise it answers is passed on as it is. */
function callNow<R>(call: () => R): Answer<R> {
  try {
    return { threw: false, value: call() };
  } catch (error) {
    return { threw: true, error };
  }
}

/**
 * `call()`'s promise, the call made at once: its rejection is the caller's to handle, as is a throw
 * before it answers, turned into a rejection; a call that answers no promise resolves to its value.
 */
function attempt<T>(call: () => Promise<T>): Promise<T> {
  const answer = callNow(call);
  if (answer.threw) return Promise.reject(answer.error instanceof Error ? answer.error : new Error(String(answer.error)));
  return Promise.resolve(answer.value);
}

interface Host {
  ports: BackgroundPorts;
  deps: Required<TrackerDeps>;
  forget(activity: Activity): void;
}

class Activity implements BackgroundHandle {
  /** The server's id for it; null until the begin is answered, and while it is declared again. */
  private id: string | null = null;
  private ended = false;
  /** Bumped by each declaration, so the answer to an older one changes nothing. */
  private generation = 0;
  /** The changes not sent yet, merged. */
  private pending: BackgroundChange | null = null;
  private sending = false;
  private sentAt = Number.NEGATIVE_INFINITY;
  private timer: unknown = null;
  /** What it shows now: what a begin declares. */
  private readonly shown: BackgroundBeginParams;
  /** When the estimate was given, by this clock: a `remainingMs` sent later says what is left then. */
  private estimateAt: number;

  constructor(private readonly host: Host, params: BackgroundBeginParams) {
    this.shown = { ...params };
    this.estimateAt = host.deps.now();
    this.declare();
  }

  update(change: BackgroundChange): void {
    if (this.ended) return;
    const shown = this.shown;
    if (change.label !== undefined) shown.label = change.label;
    if (change.detail === null) delete shown.detail;
    else if (change.detail !== undefined) shown.detail = change.detail;
    if (change.progress === null) delete shown.progress;
    else if (change.progress !== undefined) shown.progress = change.progress;
    if (change.estimate !== undefined) {
      if (change.estimate === null) delete shown.estimate;
      else shown.estimate = change.estimate;
      this.estimateAt = this.host.deps.now();
    }
    this.pending = { ...this.pending, ...change };
    this.flush();
  }

  end(): void {
    if (this.ended) return;
    this.ended = true;
    this.stopTimer();
    this.host.forget(this);
    // A begin still on its way ends what it began when its answer comes.
    if (this.id !== null) this.quietEnd(this.id);
  }

  /** Begins it on the server as it stands now; the first time, and again on a new connection. */
  declare(): void {
    if (this.ended) return;
    const generation = ++this.generation;
    this.id = null;
    this.pending = null;
    this.sending = false;
    this.stopTimer();
    const estimate = this.estimateNow();
    const params: BackgroundBeginParams = { ...this.shown, ...(estimate ? { estimate } : {}) };
    attempt(() => this.host.ports.begin(params)).then(
      (result: unknown) => {
        const id = isRecord(result) && typeof result.id === "string" ? result.id : null;
        if (id === null) return;
        if (generation !== this.generation || this.ended) {
          this.quietEnd(id);
          return;
        }
        this.id = id;
        this.flush();
      },
      // Refused (a cap) or not connected: nothing shows; a new connection declares it again.
      () => undefined,
    );
  }

  /** The estimate as it reads now: what is left of a `remainingMs`. */
  private estimateNow(): BackgroundEstimate | null {
    const estimate = this.shown.estimate;
    if (estimate === undefined) return null;
    if (!("remainingMs" in estimate)) return estimate;
    return { remainingMs: Math.max(0, Math.round(estimate.remainingMs - (this.host.deps.now() - this.estimateAt))) };
  }

  private flush(): void {
    if (this.ended || this.id === null || this.sending || this.pending === null || this.timer !== null) return;
    const { now, setTimer } = this.host.deps;
    const wait = UPDATE_GAP_MS - (now() - this.sentAt);
    if (wait > 0) {
      this.timer = setTimer(() => {
        this.timer = null;
        this.flush();
      }, wait);
      return;
    }
    const change = this.pending;
    this.pending = null;
    const generation = this.generation;
    this.sending = true;
    this.sentAt = now();
    const params: BackgroundUpdateParams = { id: this.id, ...change, ...(change.estimate ? { estimate: this.estimateNow() } : {}) };
    attempt(() => this.host.ports.update(params)).then(
      () => { this.sent(generation, null); },
      (error: unknown) => { this.sent(generation, error); },
    );
  }

  private sent(generation: number, error: unknown): void {
    if (generation !== this.generation || this.ended) return;
    this.sending = false;
    // The server no longer has it (it ended with an earlier connection): declared again as it stands.
    if (error instanceof RpcFailure && error.code === codes.notFound) this.declare();
    else this.flush();
  }

  private quietEnd(id: string): void {
    attempt(() => this.host.ports.end({ id })).catch(() => undefined);
  }

  private stopTimer(): void {
    if (this.timer !== null) this.host.deps.clearTimer(this.timer);
    this.timer = null;
  }
}

export class BackgroundTracker {
  private readonly live = new Set<Activity>();
  private readonly host: Host;

  constructor(ports: BackgroundPorts, deps: TrackerDeps = {}) {
    this.host = {
      ports,
      deps: {
        setTimer: (fn, ms) => setTimeout(fn, ms),
        clearTimer: (handle) => { clearTimeout(handle as ReturnType<typeof setTimeout>); },
        now: () => Date.now(),
        ...deps,
      },
      forget: (activity) => { this.live.delete(activity); },
    };
  }

  /** How many activities are held now. */
  get running(): number {
    return this.live.size;
  }

  /** Declares an activity; it shows until the handle's `end()`. */
  begin(params: BackgroundBeginParams): BackgroundHandle {
    const activity = new Activity(this.host, params);
    this.live.add(activity);
    return activity;
  }

  /** Runs `work` with the activity declared while it runs; its result or its error is passed on untouched. */
  async track<T>(params: BackgroundBeginParams, work: (handle: BackgroundHandle) => Promise<T> | T): Promise<T> {
    const handle = this.begin(params);
    try {
      return await work(handle);
    } finally {
      handle.end();
    }
  }

  /** The connection is ready, the first time or again: what still runs is declared on it. */
  redeclare(): void {
    for (const activity of this.live) activity.declare();
  }
}
