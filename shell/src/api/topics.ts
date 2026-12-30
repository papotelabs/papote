// Subscriptions per view: `sub` gives a snapshot at `seq`, then `patch` notices follow with
// seq + 1, + 2… A notice out of order, or an op that does not fit, means a patch was lost:
// the topic is subscribed again for a fresh snapshot. Patches are applied once per frame
// (principle 6), each through `produce`, so only the signals on their paths fire; a `set` of an
// object or array onto one of the same kind is reconciled, so the old one keeps its identity, unless a key
// the store would skip (`constructor`, `prototype`, `__proto__`) is on the way: then it is written whole. A frame's ops
// are first tried on a copy of their paths, so one that does not fit leaves the store untouched.
// A topic that keeps losing patches stops after MAX_RESUBSCRIBES and shows an error, rather
// than subscribing again for every streamed chunk.

import type { PatchNotice } from "@bindings/PatchNotice";
import type { PatchOp } from "@bindings/PatchOp";
import { batch } from "solid-js";
import { createStore, produce, reconcile, unwrap, type SetStoreFunction } from "solid-js/store";
import type { PathSeg } from "@bindings/PathSeg";
import { isRecord } from "./json";
import { PatchError, applyOp, checkOps } from "./patch";
import { RpcFailure, codes, type Method, type Methods } from "./rpc";

export interface TopicState<T> {
  /** `loading` until the first snapshot; stays `ready` while a fresh one loads. */
  status: "loading" | "ready" | "error";
  /** Why it failed, for the person. */
  error: string | null;
  /** The JSON-RPC code of the failure (`codes.notFound`…). */
  errorCode: number | null;
  data: T | undefined;
}

export interface TopicHandle<T> {
  readonly state: TopicState<T>;
  release(): void;
}

/** What the subscriptions need of the connection. */
export interface TopicTransport {
  isReady(): boolean;
  request<M extends Method>(method: M, params: Methods[M]["params"]): Promise<Methods[M]["result"]>;
  onPatch(handler: (notice: PatchNotice) => void): () => void;
  onReady(handler: () => void): () => void;
}

interface Entry {
  topic: string;
  refs: number;
  /** The last applied seq; `null` before a snapshot. */
  seq: number | null;
  /** True between `sub` and its answer: notices wait in `buffer`. */
  loading: boolean;
  buffer: PatchNotice[];
  queue: PatchOp[];
  scheduled: boolean;
  /** Bumped on each `sub`, so a late answer to an older one is ignored. */
  generation: number;
  /** Gaps since patches last applied cleanly, or since the connection was last ready. */
  gaps: number;
  state: TopicState<unknown>;
  setState: SetStoreFunction<TopicState<unknown>>;
}

export type Schedule = (fn: () => void) => void;

/** Notices of a topic held while its `sub` snapshot loads; past it, the oldest are dropped. */
export const MAX_BUFFERED_NOTICES = 100;

/** Gaps in a row, with no patch applied between them, before a topic gives up with an error. */
export const MAX_RESUBSCRIBES = 3;

const nextFrame: Schedule = (fn) => {
  if (typeof requestAnimationFrame === "function") requestAnimationFrame(() => { fn(); });
  else queueMicrotask(fn);
};

/** The child of `node` at `seg`: an own key of an object, an index of an array; undefined when it does not fit. */
function childAt(node: unknown, seg: PathSeg): unknown {
  if (typeof seg === "string") return isRecord(node) && Object.hasOwn(node, seg) ? node[seg] : undefined;
  return Array.isArray(node) ? (node[seg] as unknown) : undefined;
}

/** The value of `root` at `path`, or undefined when a segment is missing or does not fit (undefined has no child). */
function valueAt(root: unknown, path: readonly PathSeg[]): unknown {
  return path.reduce<unknown>((node, seg) => childAt(node, seg), root);
}

/**
 * The keys Solid's store refuses to write through `reconcile` or a path (`setState("data", "a",
 * …)`): it skips them without a word (solid-js/store's isUnsafeKey), which left a view showing a
 * value the server had replaced. A value or a path holding one is written through `produce`,
 * whose setter keeps `constructor` and `prototype` as plain data, and an own `__proto__` key a
 * JSON object holds as the data it is (applyOp never writes through one: patch.ts refuses it).
 */
const STORE_SKIPS: ReadonlySet<string> = new Set(["__proto__", "constructor", "prototype"]);

/** Whether `value` holds a key the store skips, at any depth; walked with a stack, so a deep value cannot overflow. */
function holdsSkippedKey(value: unknown): boolean {
  const stack: unknown[] = [value];
  while (stack.length > 0) {
    const node = stack.pop();
    if (Array.isArray(node)) {
      for (const item of node) stack.push(item);
    } else if (isRecord(node)) {
      for (const key of Object.keys(node)) {
        if (STORE_SKIPS.has(key)) return true;
        stack.push(node[key]);
      }
    }
  }
  return false;
}

/** Whether a `set` of `value` over `current` at `path` can go through reconcile without the store skipping a key of either. */
function reconcilable(path: readonly PathSeg[], current: unknown, value: unknown): boolean {
  return !path.some((seg) => typeof seg === "string" && STORE_SKIPS.has(seg)) && !holdsSkippedKey(current) && !holdsSkippedKey(value);
}

/** Whether both are objects, or both arrays: the case where a `set` can be reconciled. */
function sameKind(current: unknown, value: unknown): boolean {
  return (isRecord(current) && isRecord(value)) || (Array.isArray(current) && Array.isArray(value));
}

export class Topics {
  private readonly entries = new Map<string, Entry>();
  private resubscribeCount = 0;
  private droppedCount = 0;

  /** Gaps seen, for tests and diagnostics. */
  get resubscribes(): number {
    return this.resubscribeCount;
  }

  /** Notices dropped from a full buffer while a snapshot loaded, for tests and diagnostics. */
  get droppedWhileLoading(): number {
    return this.droppedCount;
  }

  constructor(
    private readonly transport: TopicTransport,
    private readonly schedule: Schedule = nextFrame,
  ) {
    transport.onPatch((notice) => {
      this.receive(notice);
    });
    transport.onReady(() => {
      // A new connection is a fresh start, for a topic that had given up too.
      for (const entry of this.entries.values()) {
        entry.gaps = 0;
        this.subscribe(entry);
      }
    });
  }

  /** Subscribes (or shares a subscription) to a topic; `release` when the view goes. */
  acquire<T>(topic: string): TopicHandle<T> {
    let entry = this.entries.get(topic);
    if (entry) {
      entry.refs += 1;
    } else {
      const [state, setState] = createStore<TopicState<unknown>>({
        status: "loading",
        error: null,
        errorCode: null,
        data: undefined,
      });
      entry = {
        topic, refs: 1, seq: null, loading: false, buffer: [], queue: [],
        scheduled: false, generation: 0, gaps: 0, state, setState,
      };
      this.entries.set(topic, entry);
      if (this.transport.isReady()) this.subscribe(entry);
    }
    const held = entry;
    let released = false;
    return {
      state: held.state as TopicState<T>,
      release: () => {
        if (released) return;
        released = true;
        this.release(held);
      },
    };
  }

  /**
   * Subscribes again to every topic held whose name `matches`, for a change the server tells
   * without a patch (`plugin.installedChanged`). What a topic shows stays until its new snapshot.
   */
  refresh(matches: (topic: string) => boolean): void {
    if (!this.transport.isReady()) return; // the next `hello` subscribes them all again
    for (const entry of this.entries.values()) {
      if (!matches(entry.topic)) continue;
      entry.gaps = 0;
      this.subscribe(entry);
    }
  }

  /** A topic's snapshot when a view already holds it and it has loaded; never subscribes. */
  peek(topic: string): unknown {
    return this.entries.get(topic)?.state.data;
  }

  private release(entry: Entry): void {
    entry.refs -= 1;
    if (entry.refs > 0 || this.entries.get(entry.topic) !== entry) return;
    this.entries.delete(entry.topic);
    entry.generation += 1;
    if (this.transport.isReady()) {
      this.transport.request("unsub", { topic: entry.topic }).catch(() => undefined);
    }
  }

  private subscribe(entry: Entry): void {
    entry.generation += 1;
    const generation = entry.generation;
    entry.loading = true;
    entry.buffer = [];
    entry.queue = [];
    // A frame scheduled for an older generation will not flush: let the next notice schedule one.
    entry.scheduled = false;
    this.transport.request("sub", { topic: entry.topic }).then(
      (result) => {
        if (entry.generation !== generation || this.entries.get(entry.topic) !== entry) return;
        entry.loading = false;
        entry.seq = result.seq;
        const snapshot: unknown = result.snapshot;
        batch(() => {
          if (holdsSkippedKey(snapshot) || holdsSkippedKey(unwrap(entry.state.data))) {
            // Reconciled, a key the store skips would keep the old snapshot's value: replaced whole.
            entry.setState(produce((draft) => { draft.data = snapshot; }));
          } else {
            entry.setState("data", reconcile<unknown, unknown>(snapshot, { key: "id" }));
          }
          entry.setState({ status: "ready", error: null, errorCode: null });
        });
        const buffered = entry.buffer;
        entry.buffer = [];
        for (const notice of buffered) this.receive(notice);
      },
      (error: unknown) => {
        if (entry.generation !== generation) return;
        entry.loading = false;
        const failure = error instanceof RpcFailure ? error : null;
        // A lost socket: the next `hello` subscribes again.
        if (failure?.code === codes.disconnected) return;
        entry.setState({
          status: "error",
          error: failure?.message ?? "The subscription failed.",
          errorCode: failure?.code ?? null,
        });
      },
    );
  }

  private receive(notice: PatchNotice): void {
    const entry = this.entries.get(notice.topic);
    if (!entry) return;
    if (entry.loading) {
      // At most MAX_BUFFERED_NOTICES, the oldest dropped. Safe: a dropped notice is
      // either in the snapshot already, or leaves a gap the seq check below resubscribes for.
      if (entry.buffer.length >= MAX_BUFFERED_NOTICES) {
        entry.buffer.shift();
        this.droppedCount += 1;
      }
      entry.buffer.push(notice);
      return;
    }
    if (entry.seq === null || notice.seq <= entry.seq) return; // already in the snapshot
    if (notice.seq !== entry.seq + 1) {
      this.gap(entry);
      return;
    }
    entry.seq = notice.seq;
    entry.queue.push(...notice.ops);
    if (!entry.scheduled) {
      entry.scheduled = true;
      const generation = entry.generation;
      this.schedule(() => {
        // A `sub` since then has reset `scheduled`: the flag is no longer this frame's.
        if (entry.generation !== generation) return;
        entry.scheduled = false;
        this.flush(entry);
      });
    }
  }

  private flush(entry: Entry): void {
    if (entry.queue.length === 0) return;
    const ops = entry.queue;
    entry.queue = [];
    try {
      checkOps(unwrap(entry.state.data), ops);
    } catch (error) {
      if (!(error instanceof PatchError)) throw error;
      this.gap(entry);
      return;
    }
    batch(() => {
      for (const op of ops) {
        const current = op.op === "set" ? valueAt(unwrap(entry.state.data), op.path) : undefined;
        if (op.op === "set" && sameKind(current, op.value) && reconcilable(op.path, current, op.value)) {
          // A header published whole: reconcile keeps the object's identity, so only the changed
          // fields notify and a list row keyed by the object is not built again.
          (entry.setState as (...args: unknown[]) => void)("data", ...op.path, reconcile(op.value, { key: "id" }));
        } else {
          entry.setState(
            produce((draft) => {
              applyOp(draft.data, op);
            }),
          );
        }
      }
    });
    entry.gaps = 0;
  }

  private gap(entry: Entry): void {
    this.resubscribeCount += 1;
    entry.seq = null;
    entry.queue = [];
    entry.gaps += 1;
    if (entry.gaps > MAX_RESUBSCRIBES) {
      this.giveUp(entry);
      return;
    }
    if (this.transport.isReady()) this.subscribe(entry);
  }

  /** Stops resubscribing a topic whose patches keep not fitting; the next `hello` tries again. */
  private giveUp(entry: Entry): void {
    entry.generation += 1; // a frame or a `sub` answer still on its way is dropped
    entry.loading = false;
    entry.buffer = [];
    entry.scheduled = false;
    entry.setState({ status: "error", error: "This view keeps losing its updates.", errorCode: null });
  }
}
