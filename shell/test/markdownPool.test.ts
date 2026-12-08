// The Markdown worker pool (state/markdownPool.ts), with fake workers and fake timers: a parse
// past its budget terminates its worker and the next job gets a fresh one; a failed worker is
// replaced; a cancelled or stale answer never reaches its caller.

import { describe, expect, it } from "vitest";
import type { MdBlock } from "../src/state/markdown";
import type { MarkdownJob } from "../src/state/markdownJob";
import { createMarkdownPool, type ParseRequest, type ParseResult, type WorkerLike } from "../src/state/markdownPool";

class FakeWorker implements WorkerLike {
  onmessage: ((event: MessageEvent) => void) | null = null;
  onerror: ((event: ErrorEvent) => void) | null = null;
  onmessageerror: ((event: MessageEvent) => void) | null = null;
  readonly received: ParseRequest[] = [];
  terminated = false;
  postMessage(message: unknown): void {
    this.received.push(message as ParseRequest);
  }
  terminate(): void {
    this.terminated = true;
  }
  /** Answers the request `at` (the last by default) with `blocks`. */
  answer(blocks: MdBlock[], at = this.received.length - 1): void {
    const request = this.received[at];
    if (!request) throw new Error("no such request");
    this.onmessage?.({ data: { id: request.id, blocks } } as MessageEvent);
  }
  send(data: unknown): void {
    this.onmessage?.({ data } as MessageEvent);
  }
  fail(): void {
    this.onerror?.({} as ErrorEvent);
  }
}

/** Timers run by hand: `fire()` runs every timer due by `now`. */
function fakeTimers() {
  let now = 0;
  let next = 1;
  const timers = new Map<number, { at: number; run: () => void }>();
  return {
    setTimer: (run: () => void, ms: number) => {
      const id = next++;
      timers.set(id, { at: now + ms, run });
      return id;
    },
    clearTimer: (id: unknown) => { timers.delete(id as number); },
    advance(ms: number) {
      now += ms;
      for (const [id, t] of [...timers]) {
        if (t.at <= now) {
          timers.delete(id);
          t.run();
        }
      }
    },
    get pending() { return timers.size; },
  };
}

const job = (text: string): MarkdownJob => ({ kind: "message", text });
const para = (value: string): MdBlock[] => [{ t: "p", children: [{ t: "text", value }] }];

function setup(size = 1) {
  const workers: FakeWorker[] = [];
  const timers = fakeTimers();
  const pool = createMarkdownPool({
    spawn: () => {
      const w = new FakeWorker();
      workers.push(w);
      return w;
    },
    size,
    budget: () => 2000,
    setTimer: timers.setTimer,
    clearTimer: timers.clearTimer,
  });
  const results: ParseResult[] = [];
  const parse = (text: string) => pool.parse(job(text), (r) => results.push(r));
  return { pool, workers, timers, results, parse };
}

describe("the Markdown worker pool", () => {
  it("starts a worker on first use and answers a job's blocks", () => {
    const { workers, results, parse, timers } = setup();
    expect(workers).toHaveLength(0);
    parse("**a**");
    expect(workers).toHaveLength(1);
    expect(workers[0]?.received[0]?.job).toEqual(job("**a**"));
    workers[0]?.answer(para("a"));
    expect(results).toEqual([{ status: "ok", blocks: para("a") }]);
    expect(timers.pending).toBe(0);
  });

  it("terminates a worker past the budget, answers timeout, and starts a fresh one for the next job", () => {
    const { workers, results, parse, timers } = setup();
    parse("hostile");
    parse("next");
    timers.advance(1999);
    expect(results).toEqual([]);
    timers.advance(1);
    expect(results).toEqual([{ status: "timeout" }]);
    expect(workers[0]?.terminated).toBe(true);
    // The waiting job went to a fresh worker, its budget counted from then.
    expect(workers).toHaveLength(2);
    expect(workers[1]?.received.map((r) => r.job.text)).toEqual(["next"]);
    workers[1]?.answer(para("next"));
    expect(results.at(-1)).toEqual({ status: "ok", blocks: para("next") });
  });

  it("ignores a late answer from a terminated worker", () => {
    const { workers, results, parse, timers } = setup();
    parse("hostile");
    timers.advance(2000);
    // Its handler is gone, but a message already queued must not reach anyone.
    workers[0]?.send({ id: workers[0].received[0]?.id, blocks: para("late") });
    expect(results).toEqual([{ status: "timeout" }]);
  });

  it("replaces a worker that fails and answers error", () => {
    const { workers, results, parse } = setup();
    parse("a");
    workers[0]?.fail();
    expect(results).toEqual([{ status: "error" }]);
    expect(workers[0]?.terminated).toBe(true);
    parse("b");
    expect(workers).toHaveLength(2);
    workers[1]?.answer(para("b"));
    expect(results.at(-1)).toEqual({ status: "ok", blocks: para("b") });
  });

  it("answers error when the parse threw in the worker, keeping the worker", () => {
    const { workers, results, parse } = setup();
    parse("a");
    workers[0]?.send({ id: workers[0].received[0]?.id, failed: true });
    expect(results).toEqual([{ status: "error" }]);
    expect(workers[0]?.terminated).toBe(false);
  });

  it("answers error when no worker can start", async () => {
    const results: ParseResult[] = [];
    const pool = createMarkdownPool({ spawn: () => { throw new Error("CSP"); }, size: 1 });
    pool.parse(job("a"), (r) => results.push(r));
    pool.parse(job("b"), (r) => results.push(r));
    await Promise.resolve();
    await Promise.resolve();
    expect(results).toEqual([{ status: "error" }, { status: "error" }]);
  });

  it("drops a cancelled job still waiting, and a cancelled running job's answer", () => {
    const { workers, results, parse } = setup();
    const cancelFirst = parse("first");
    const cancelSecond = parse("second");
    parse("third");
    cancelSecond();
    const first = workers[0];
    cancelFirst();
    // Its handler is gone with its worker: an answer already queued reaches no one.
    first?.send({ id: first.received[0]?.id, blocks: para("first") });
    expect(results).toEqual([]);
    // "second" never reached a worker.
    expect(workers.flatMap((w) => w.received.map((r) => r.job.text))).toEqual(["first", "third"]);
    workers[1]?.answer(para("third"));
    expect(results).toEqual([{ status: "ok", blocks: para("third") }]);
  });

  it("frees a cancelled running job's slot at once, not when its budget ends", () => {
    const { workers, results, parse, timers } = setup(2);
    const cancelA = parse("slow a");
    const cancelB = parse("slow b");
    parse("next");
    // Both slots are taken; "next" waits.
    expect(workers.map((w) => w.received.length)).toEqual([1, 1]);
    cancelA();
    cancelB();
    expect(workers[0]?.terminated).toBe(true);
    expect(workers[1]?.terminated).toBe(true);
    // "next" runs now on a fresh worker, without waiting for the 2 s budgets.
    expect(workers[2]?.received.map((r) => r.job.text)).toEqual(["next"]);
    expect(timers.pending).toBe(1);
    workers[2]?.answer(para("next"));
    expect(results).toEqual([{ status: "ok", blocks: para("next") }]);
    // A cancel after the answer changes nothing.
    cancelA();
    expect(workers).toHaveLength(3);
  });

  it("drops an answer that is not its worker's current job, and a malformed one", () => {
    const { workers, results, parse } = setup();
    parse("a");
    workers[0]?.send({ id: 999, blocks: para("stale") });
    workers[0]?.send({ id: workers[0].received[0]?.id, blocks: "not blocks" });
    workers[0]?.send(null);
    expect(results).toEqual([]);
  });

  it("runs as many jobs at once as it has workers, the rest waiting", () => {
    const { workers, parse, timers } = setup(2);
    parse("a");
    parse("b");
    parse("c");
    expect(workers).toHaveLength(2);
    expect(workers.map((w) => w.received.length)).toEqual([1, 1]);
    // A slow job on one worker does not hold up the other.
    workers[1]?.answer(para("b"));
    expect(workers[1]?.received.map((r) => r.job.text)).toEqual(["b", "c"]);
    expect(timers.pending).toBe(2);
  });

  it("dispose terminates every worker and calls nobody back", () => {
    const { pool, workers, results, parse, timers } = setup(2);
    parse("a");
    parse("b");
    parse("c");
    pool.dispose();
    expect(workers.every((w) => w.terminated)).toBe(true);
    timers.advance(5000);
    expect(results).toEqual([]);
  });
});
