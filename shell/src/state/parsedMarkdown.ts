// A Markdown text's blocks, for a Solid component: parsed on the page when small and plain
// enough (markdownJob.ts's parsesInline, about 20 ms at worst), else by the shared worker pool
// (markdownPool.ts), so a hostile text never freezes the window.
//
// - A small text is parsed at once, in the same render: no flash, no delay.
// - A text sent to the worker keeps the blocks shown so far until it answers (none before the
//   first answer: `ready` is false then).
// - Each surface has at most one parse running and one waiting; a newer text replaces the one
//   waiting, and an answer older than what is shown is dropped. A text that streams in so keeps
//   showing its latest parse rather than waiting for the stream to end.
// - A parse past its budget, or a failed worker, shows the text plain (`plain`), with its reason.

import { createComputed, createMemo, createSignal, on, onCleanup, untrack, type Accessor } from "solid-js";
import type { MdBlock } from "./markdown";
import { markdownCache } from "./markdownCache";
import { jobMax, parseJob, parsesInline, type MarkdownJob } from "./markdownJob";
import type { MarkdownStream } from "./markdownTail";
import { keepBlocks } from "./sameBlocks";
import { createMarkdownPool, type MarkdownPool, type ParseResult } from "./markdownPool";

export interface ParsedMarkdown {
  blocks: MdBlock[];
  /** Shown as plain text instead of blocks: why (`timeout`: too slow to format; `error`: the worker failed), and the text cut to its limit. */
  plain: { reason: "timeout" | "error"; text: string } | null;
  /** False until the first parse of a text sent to the worker answers. */
  ready: boolean;
}

/** Workers in the pool: one parses a slow text while the other keeps the rest of the page moving. */
export const POOL_SIZE = 2;

let shared: MarkdownPool | null = null;

/** The pool every Markdown surface shares, started on first use. */
export function markdownPool(): MarkdownPool {
  shared ??= createMarkdownPool({
    spawn: () => new Worker(new URL("./markdown.worker.ts", import.meta.url), { type: "module", name: "markdown" }),
    size: POOL_SIZE,
  });
  return shared;
}

/** What a worker's result shows for `job`. */
export function shownOf(job: MarkdownJob, result: ParseResult): ParsedMarkdown {
  if (result.status === "ok") return { blocks: result.blocks, plain: null, ready: true };
  return { blocks: [], plain: { reason: result.status, text: job.text.slice(0, jobMax(job)) }, ready: true };
}

const NOTHING_YET: ParsedMarkdown = { blocks: [], plain: null, ready: false };

/** Empties the cache of parsed texts (tests, and a way to free memory). */
export function clearParsedMarkdownCache(): void {
  markdownCache().clear();
}

/**
 * The blocks of `job()`, kept up to date; call in a component (it cleans up with its owner).
 * `options.cache` (default on) says whether a result is read from and kept in the shared cache:
 * a stream's partial texts turn it off.
 */
export function createParsedMarkdown(
  job: Accessor<MarkdownJob>,
  pool: () => MarkdownPool = markdownPool,
  options: { cache?: () => boolean } = {},
): Accessor<ParsedMarkdown> {
  // What this surface showed last: a re-parse keeps the identity of the blocks that did not change.
  let last: MdBlock[] = [];
  const keep = (blocks: MdBlock[]): MdBlock[] => (last = keepBlocks(last, blocks));
  const cache = markdownCache();
  const stream: MarkdownStream = { tree: null };

  const routed = createMemo(() => {
    const j = job();
    // Not tracked: a stream ending must not parse its text again.
    const cached = untrack(options.cache ?? (() => true));
    let blocks: MdBlock[] | null = null;
    const hit = cached ? cache.get(j) : undefined;
    if (hit !== undefined) blocks = keep(hit);
    else if (parsesInline(j.text)) {
      // A stream's partial text re-parses only its tail; a cached (final) text starts over.
      if (cached) stream.tree = null;
      const parsed = cached ? parseJob(j) : parseJob(j, stream);
      if (cached) cache.set(j, parsed);
      blocks = keep(parsed);
    }
    return { job: j, blocks, cached };
  });
  const [late, setLate] = createSignal<ParsedMarkdown>(NOTHING_YET);

  // Requests to the pool: `seq` numbers them, `shownSeq` is the newest whose answer is shown.
  let seq = 0;
  let shownSeq = 0;
  let running: (() => void) | null = null;
  let waiting: { seq: number; job: MarkdownJob; cached: boolean } | null = null;

  const send = (n: number, j: MarkdownJob, cached: boolean) => {
    running = pool().parse(j, (result) => {
      running = null;
      if (n > shownSeq) {
        shownSeq = n;
        const shown = shownOf(j, result);
        if (result.status === "ok" && cached) cache.set(j, result.blocks);
        setLate({ ...shown, blocks: keep(shown.blocks) });
      }
      const next = waiting;
      waiting = null;
      if (next) send(next.seq, next.job, next.cached);
    });
  };
  const stop = () => {
    running?.();
    running = null;
    waiting = null;
    // Any answer still on its way is older than what is shown now.
    shownSeq = seq;
  };

  createComputed(on(routed, (r, before) => {
    if (r.blocks !== null) {
      stop();
      return;
    }
    // A text grown past parsesInline keeps its last blocks until the worker answers; one already
    // in the worker keeps its last answer.
    if (before?.blocks) setLate({ blocks: before.blocks, plain: null, ready: true });
    seq += 1;
    if (running) waiting = { seq, job: r.job, cached: r.cached };
    else send(seq, r.job, r.cached);
  }));
  onCleanup(stop);

  return createMemo(() => {
    const blocks = routed().blocks;
    return blocks !== null ? { blocks, plain: null, ready: true } : late();
  });
}
