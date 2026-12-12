// The Markdown parsing workers: a small pool every Markdown surface shares, so a hostile text
// can never freeze the window (the parser is quadratic on some runs, markdownJob.ts).
//
// - Each worker parses one job at a time; the jobs wait here, not in the worker's queue, so a
//   job's time budget counts from when its worker starts it.
// - A job that runs past its budget has its worker terminated (the only way to stop a parse);
//   the slot starts a fresh worker for the next job, and the caller hears `timeout`.
// - A worker that fails (it cannot start, or throws outside a parse) is replaced the same way;
//   its job's caller hears `error`.
// - A cancelled job never calls back: still waiting, it is dropped; already running, its worker
//   is terminated like a timed-out one, so its slot is free at once. Each answer carries its
//   job's id, and one that is not the slot's current job is dropped.
// Workers start on first use. The pool holds no Solid state: parsedMarkdown.ts adapts it.

import type { MdBlock } from "./markdown";
import { parseBudget, type MarkdownJob } from "./markdownJob";

/** What the pool needs of a Worker; tests give a fake. */
export interface WorkerLike {
  postMessage(message: unknown): void;
  terminate(): void;
  onmessage: ((event: MessageEvent) => void) | null;
  onerror: ((event: ErrorEvent) => void) | null;
  onmessageerror: ((event: MessageEvent) => void) | null;
}

/** What the page posts to a worker. */
export interface ParseRequest {
  id: number;
  job: MarkdownJob;
}

/** What a worker answers: the blocks, or that the parse threw. */
export type ParseAnswer = { id: number; blocks: MdBlock[] } | { id: number; failed: true };

export type ParseResult =
  | { status: "ok"; blocks: MdBlock[] }
  /** The parse ran past its budget; its worker was terminated. */
  | { status: "timeout" }
  /** The worker failed, or the parse threw. */
  | { status: "error" };

export interface PoolOptions {
  /** Starts one worker; may throw. */
  spawn: () => WorkerLike;
  /** How many workers at most. */
  size: number;
  /** A job's budget, in ms; markdownJob.ts's parseBudget by default. */
  budget?: (job: MarkdownJob) => number;
  setTimer?: (run: () => void, ms: number) => unknown;
  clearTimer?: (timer: unknown) => void;
}

export interface MarkdownPool {
  /** Parses `job`; `done` is called once, unless the returned cancel runs first. */
  parse(job: MarkdownJob, done: (result: ParseResult) => void): () => void;
  /** Terminates every worker and drops every job, without calling back. */
  dispose(): void;
}

interface Pending {
  id: number;
  job: MarkdownJob;
  done: (result: ParseResult) => void;
  cancelled: boolean;
}

interface Slot {
  worker: WorkerLike | null;
  current: Pending | null;
  timer: unknown;
}

/** An answer of the shape markdown.worker.ts posts, or null. */
function answerOf(data: unknown): ParseAnswer | null {
  if (typeof data !== "object" || data === null || !("id" in data) || typeof data.id !== "number") return null;
  if ("blocks" in data && Array.isArray(data.blocks)) return { id: data.id, blocks: data.blocks as MdBlock[] };
  if ("failed" in data && data.failed === true) return { id: data.id, failed: true };
  return null;
}

export function createMarkdownPool(options: PoolOptions): MarkdownPool {
  const budget = options.budget ?? parseBudget;
  const setTimer = options.setTimer ?? ((run: () => void, ms: number) => setTimeout(run, ms));
  const clearTimer = options.clearTimer ?? ((timer: unknown) => { clearTimeout(timer as ReturnType<typeof setTimeout>); });
  const slots: Slot[] = Array.from({ length: Math.max(1, options.size) }, () => ({ worker: null, current: null, timer: undefined }));
  const queue: Pending[] = [];
  let nextId = 1;

  /** Ends the slot's current job with `result` (unless cancelled) and starts the next. */
  const finish = (slot: Slot, result: ParseResult) => {
    const job = slot.current;
    clearTimer(slot.timer);
    slot.timer = undefined;
    slot.current = null;
    if (job && !job.cancelled) job.done(result);
    pump();
  };

  /** Stops the slot's worker: a fresh one starts with the next job. */
  const drop = (slot: Slot) => {
    const worker = slot.worker;
    slot.worker = null;
    if (!worker) return;
    worker.onmessage = null;
    worker.onerror = null;
    worker.onmessageerror = null;
    worker.terminate();
  };

  const start = (slot: Slot): WorkerLike => {
    const worker = options.spawn();
    worker.onmessage = (event) => {
      const answer = answerOf(event.data);
      if (answer === null || slot.current?.id !== answer.id) return;
      finish(slot, "blocks" in answer ? { status: "ok", blocks: answer.blocks } : { status: "error" });
    };
    const fail = () => {
      drop(slot);
      finish(slot, { status: "error" });
    };
    worker.onerror = fail;
    worker.onmessageerror = fail;
    return worker;
  };

  const run = (slot: Slot, job: Pending) => {
    slot.current = job;
    let worker: WorkerLike;
    try {
      worker = slot.worker ?? start(slot);
      slot.worker = worker;
      const request: ParseRequest = { id: job.id, job: job.job };
      worker.postMessage(request);
    } catch {
      drop(slot);
      // A worker that cannot start fails its job now, not after the budget; the caller shows plain text.
      queueMicrotask(() => { if (slot.current === job) finish(slot, { status: "error" }); });
      return;
    }
    slot.timer = setTimer(() => {
      if (slot.current !== job) return;
      drop(slot);
      finish(slot, { status: "timeout" });
    }, budget(job.job));
  };

  function pump(): void {
    for (const slot of slots) {
      if (slot.current !== null) continue;
      const job = queue.shift();
      if (!job) return;
      run(slot, job);
    }
  }

  return {
    parse(job, done) {
      const pending: Pending = { id: nextId++, job, done, cancelled: false };
      queue.push(pending);
      pump();
      return () => {
        pending.cancelled = true;
        const at = queue.indexOf(pending);
        if (at >= 0) {
          queue.splice(at, 1);
          return;
        }
        // Running: its worker is stopped, so the slot goes to the next job now, not at the budget's end.
        const slot = slots.find((s) => s.current === pending);
        if (!slot) return;
        drop(slot);
        finish(slot, { status: "error" });
      };
    },
    dispose() {
      queue.length = 0;
      for (const slot of slots) {
        if (slot.current) slot.current.cancelled = true;
        clearTimer(slot.timer);
        slot.timer = undefined;
        slot.current = null;
        drop(slot);
      }
    },
  };
}
