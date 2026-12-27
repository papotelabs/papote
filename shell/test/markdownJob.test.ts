// What decides where a Markdown text is parsed (state/markdownJob.ts), the job parse itself as a
// plain function, the worker's message handler, and what a surface shows for each answer
// (state/parsedMarkdown.ts), a hostile text falling back to plain text.

import { createRoot, createSignal } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { MAX_DOCUMENT, MAX_MARKDOWN, documentMarkdown, messageMarkdown, renderableMarkdown, type MdBlock } from "../src/state/markdown";
import { PARSE_BUDGET_MS, SYNC_MAX_CHARS, SYNC_MAX_DELIMITERS, parseBudget, parseJob, parsesInline, type MarkdownJob } from "../src/state/markdownJob";
import type { MarkdownPool, ParseAnswer, ParseResult } from "../src/state/markdownPool";
import { clearParsedMarkdownCache, createParsedMarkdown, shownOf } from "../src/state/parsedMarkdown";

describe("where a Markdown text is parsed", () => {
  it("parses a small, ordinary text on the page", () => {
    expect(parsesInline("# Title\n\nSome **bold**, a [link](https://papote.dev) and `code`.")).toBe(true);
    expect(parsesInline("x".repeat(SYNC_MAX_CHARS))).toBe(true);
  });

  it("sends a long text to the worker", () => {
    expect(parsesInline("x".repeat(SYNC_MAX_CHARS + 1))).toBe(false);
  });

  it("sends a short text dense in `[`, `*` or `_` to the worker", () => {
    expect(parsesInline("_a*".repeat(SYNC_MAX_DELIMITERS / 2))).toBe(true);
    expect(parsesInline("_a*".repeat(SYNC_MAX_DELIMITERS / 2 + 1))).toBe(false);
    for (const run of ["[a](", "*_", "[a][", "[^a"]) expect(parsesInline(run.repeat(1000))).toBe(false);
  });

  it("gives a parse 2 s, and more for a long text", () => {
    expect(parseBudget({ kind: "message", text: "" })).toBe(PARSE_BUDGET_MS);
    expect(parseBudget({ kind: "document", text: "x".repeat(MAX_DOCUMENT * 2), headingOffset: 0, wikiLinks: false })).toBe(PARSE_BUDGET_MS + 512 * 4);
    expect(parseBudget({ kind: "store", text: "x".repeat(MAX_DOCUMENT), aboutImages: [] })).toBe(PARSE_BUDGET_MS + Math.ceil(MAX_MARKDOWN / 1024) * 4);
  });
});

describe("a parse job", () => {
  const text = "## Install\n\n[the docs](https://papote.dev) and [[file:src/main.rs]] ![shot](a.png)";

  it("parses each kind as markdown.ts does", () => {
    expect(parseJob({ kind: "message", text })).toEqual(messageMarkdown(text));
    expect(parseJob({ kind: "document", text, headingOffset: 2, wikiLinks: true })).toEqual(documentMarkdown(text, 2, true));
    expect(parseJob({ kind: "store", text, aboutImages: ["a.png"] })).toEqual(renderableMarkdown(text, ["a.png"]));
  });

  it("makes plain data a worker can post back", () => {
    const blocks = parseJob({ kind: "document", text, headingOffset: 0, wikiLinks: true });
    expect(structuredClone(blocks)).toEqual(blocks);
  });
});

describe("the worker's message handler", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.resetModules();
  });

  it("answers each request's blocks under its id", async () => {
    const posted: ParseAnswer[] = [];
    const scope: { onmessage: ((e: { data: unknown }) => void) | null; postMessage: (m: ParseAnswer) => void } = {
      onmessage: null,
      postMessage: (m) => posted.push(m),
    };
    vi.stubGlobal("self", scope);
    await import("../src/state/markdown.worker");
    const job: MarkdownJob = { kind: "message", text: "**hi**" };
    scope.onmessage?.({ data: { id: 7, job } });
    expect(posted).toEqual([{ id: 7, blocks: messageMarkdown("**hi**") }]);
    // A job it cannot read answers `failed`, not silence.
    scope.onmessage?.({ data: { id: 8, job: { kind: "message", text: null } } });
    expect(posted.at(-1)).toEqual({ id: 8, failed: true });
  });
});

/** A pool that records jobs and answers when the test says. */
function manualPool() {
  const jobs: { job: MarkdownJob; done: (r: ParseResult) => void; cancelled: boolean }[] = [];
  const pool: MarkdownPool = {
    parse(job, done) {
      const entry = { job, done, cancelled: false };
      jobs.push(entry);
      return () => { entry.cancelled = true; };
    },
    dispose() {},
  };
  const answer = (at: number, result: ParseResult) => {
    const entry = jobs[at];
    if (!entry) throw new Error("no such job");
    if (!entry.cancelled) entry.done(result);
  };
  return { pool, jobs, answer };
}

const para = (value: string): MdBlock[] => [{ t: "p", children: [{ t: "text", value }] }];
const big = (word: string) => `${word} ${"x".repeat(SYNC_MAX_CHARS)}`;

describe("a surface's parsed Markdown", () => {
  // Results are cached across surfaces: each test starts with none.
  beforeEach(() => { clearParsedMarkdownCache(); });

  it("parses a small text at once, without the pool", () => {
    const { pool, jobs } = manualPool();
    createRoot((dispose) => {
      const parsed = createParsedMarkdown(() => ({ kind: "message", text: "**a**" }), () => pool);
      expect(parsed()).toEqual({ blocks: messageMarkdown("**a**"), plain: null, ready: true });
      dispose();
    });
    expect(jobs).toHaveLength(0);
  });

  it("shows nothing, not ready, until the worker answers a large text", () => {
    const { pool, jobs, answer } = manualPool();
    createRoot((dispose) => {
      const parsed = createParsedMarkdown(() => ({ kind: "message", text: big("a") }), () => pool);
      expect(parsed()).toEqual({ blocks: [], plain: null, ready: false });
      answer(0, { status: "ok", blocks: para("a") });
      expect(parsed()).toEqual({ blocks: para("a"), plain: null, ready: true });
      expect(jobs).toHaveLength(1);
      dispose();
    });
  });

  it("keeps a small text's blocks while it grows past the limit, until the worker answers", () => {
    const { pool, answer } = manualPool();
    createRoot((dispose) => {
      const [text, setText] = createSignal("**small**");
      const parsed = createParsedMarkdown(() => ({ kind: "message", text: text() }), () => pool);
      const small = parsed().blocks;
      setText(big("grown"));
      expect(parsed().blocks).toBe(small);
      answer(0, { status: "ok", blocks: para("grown") });
      expect(parsed().blocks).toEqual(para("grown"));
      dispose();
    });
  });

  it("keeps one parse running and the newest waiting while a text streams, dropping the ones between", () => {
    const { pool, jobs, answer } = manualPool();
    createRoot((dispose) => {
      const [text, setText] = createSignal(big("1"));
      const parsed = createParsedMarkdown(() => ({ kind: "message", text: text() }), () => pool);
      setText(big("2"));
      setText(big("3"));
      // "2" was replaced while it waited: only "1" was sent.
      expect(jobs.map((j) => j.job.text.slice(0, 1))).toEqual(["1"]);
      answer(0, { status: "ok", blocks: para("1") });
      // The older answer is still newer than what was shown: shown, and "3" sent.
      expect(parsed().blocks).toEqual(para("1"));
      expect(jobs.map((j) => j.job.text.slice(0, 1))).toEqual(["1", "3"]);
      answer(1, { status: "ok", blocks: para("3") });
      expect(parsed().blocks).toEqual(para("3"));
      dispose();
    });
  });

  it("drops the worker's answer once the text is small again", () => {
    const { pool, jobs, answer } = manualPool();
    createRoot((dispose) => {
      const [text, setText] = createSignal(big("a"));
      const parsed = createParsedMarkdown(() => ({ kind: "message", text: text() }), () => pool);
      setText("*b*");
      expect(jobs[0]?.cancelled).toBe(true);
      answer(0, { status: "ok", blocks: para("a") });
      expect(parsed().blocks).toEqual(messageMarkdown("*b*"));
      dispose();
    });
  });

  it("shows a hostile text that timed out as plain text, with its reason", () => {
    const { pool, answer } = manualPool();
    const hostile = "_a*".repeat(100_000);
    createRoot((dispose) => {
      const parsed = createParsedMarkdown(() => ({ kind: "message", text: hostile }), () => pool);
      answer(0, { status: "timeout" });
      expect(parsed()).toEqual({ blocks: [], plain: { reason: "timeout", text: hostile.slice(0, MAX_DOCUMENT) }, ready: true });
      dispose();
    });
  });

  it("shows the text plain when the worker failed, cut to its kind's limit", () => {
    const text = "y".repeat(MAX_MARKDOWN + 10);
    expect(shownOf({ kind: "store", text, aboutImages: [] }, { status: "error" }).plain).toEqual({ reason: "error", text: text.slice(0, MAX_MARKDOWN) });
  });

  it("cancels its parse when the surface goes away", () => {
    const { pool, jobs } = manualPool();
    createRoot((dispose) => {
      createParsedMarkdown(() => ({ kind: "message", text: big("a") }), () => pool);
      dispose();
    });
    expect(jobs[0]?.cancelled).toBe(true);
  });
});
