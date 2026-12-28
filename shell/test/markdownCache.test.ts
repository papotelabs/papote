// The cache of parsed Markdown: its bounds, and its use by createParsedMarkdown.

import { createRoot, createSignal } from "solid-js";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createBlockCache } from "../src/state/markdownCache";
import type { MarkdownJob } from "../src/state/markdownJob";
import type { MdBlock } from "../src/state/markdown";
import { clearParsedMarkdownCache, createParsedMarkdown } from "../src/state/parsedMarkdown";
import { markdownCache } from "../src/state/markdownCache";
import type { MarkdownPool } from "../src/state/markdownPool";

const parseJobSpy = vi.hoisted(() => vi.fn());
vi.mock("../src/state/markdownJob", async (importOriginal) => {
  const original = await importOriginal<typeof import("../src/state/markdownJob")>();
  parseJobSpy.mockImplementation(original.parseJob);
  return { ...original, parseJob: parseJobSpy };
});

const blocks = (value: string): MdBlock[] => [{ t: "p", children: [{ t: "text", value }] }];
const msg = (text: string): MarkdownJob => ({ kind: "message", text });
const doc = (text: string, headingOffset: number): MarkdownJob => ({ kind: "document", text, headingOffset, wikiLinks: false });
const noPool: () => MarkdownPool = () => {
  throw new Error("no pool expected");
};

describe("createBlockCache", () => {
  it("keeps a job by its text and its other fields", () => {
    const cache = createBlockCache(10, 1000);
    cache.set(doc("# a", 0), blocks("zero"));
    cache.set(doc("# a", 1), blocks("one"));
    expect(cache.get(doc("# a", 0))).toEqual(blocks("zero"));
    expect(cache.get(doc("# a", 1))).toEqual(blocks("one"));
    expect(cache.get(doc("# a", 2))).toBeUndefined();
    expect(cache.get(msg("# a"))).toBeUndefined();
    expect(cache.size()).toEqual({ entries: 2, chars: 3 });
  });

  it("evicts the least recently used past its entry bound", () => {
    const cache = createBlockCache(2, 1000);
    cache.set(msg("a"), blocks("a"));
    cache.set(msg("b"), blocks("b"));
    cache.get(msg("a"));
    cache.set(msg("c"), blocks("c"));
    expect(cache.get(msg("b"))).toBeUndefined();
    expect(cache.get(msg("a"))).toBeDefined();
    expect(cache.get(msg("c"))).toBeDefined();
    expect(cache.size().entries).toBe(2);
  });

  it("evicts the oldest past its character bound, and skips a text over it", () => {
    const cache = createBlockCache(10, 10);
    cache.set(msg("aaaa"), blocks("a"));
    cache.set(msg("bbbb"), blocks("b"));
    cache.set(msg("cccc"), blocks("c"));
    expect(cache.get(msg("aaaa"))).toBeUndefined();
    expect(cache.size()).toEqual({ entries: 2, chars: 8 });
    cache.set(msg("x".repeat(11)), blocks("x"));
    expect(cache.size()).toEqual({ entries: 2, chars: 8 });
  });

  it("replaces the blocks of a job set again, and clears", () => {
    const cache = createBlockCache(10, 100);
    cache.set(msg("a"), blocks("1"));
    cache.set(msg("a"), blocks("2"));
    expect(cache.get(msg("a"))).toEqual(blocks("2"));
    expect(cache.size()).toEqual({ entries: 1, chars: 1 });
    cache.clear();
    expect(cache.size()).toEqual({ entries: 0, chars: 0 });
  });
});

describe("createParsedMarkdown with the cache", () => {
  beforeEach(() => {
    clearParsedMarkdownCache();
    parseJobSpy.mockClear();
  });

  const shownIn = (job: () => MarkdownJob, cache?: () => boolean) =>
    createRoot((dispose) => {
      const parsed = createParsedMarkdown(job, noPool, cache ? { cache } : undefined);
      const out = parsed();
      dispose();
      return out;
    });

  it("parses the same job once for two surfaces, one after the other", () => {
    const first = shownIn(() => msg("**a**"));
    const second = shownIn(() => msg("**a**"));
    expect(parseJobSpy).toHaveBeenCalledTimes(1);
    expect(second.ready).toBe(true);
    // The blocks themselves are shared between surfaces.
    expect(second.blocks[0]).toBe(first.blocks[0]);
  });

  it("misses when another field of the job differs", () => {
    shownIn(() => doc("# a", 0));
    shownIn(() => doc("# a", 1));
    expect(parseJobSpy).toHaveBeenCalledTimes(2);
    shownIn(() => doc("# a", 1));
    expect(parseJobSpy).toHaveBeenCalledTimes(2);
  });

  it("adds no entry while the cache is off", () => {
    shownIn(() => msg("partial *te"), () => false);
    shownIn(() => msg("partial *te"), () => false);
    expect(parseJobSpy).toHaveBeenCalledTimes(2);
    expect(markdownCache().size().entries).toBe(0);
  });

  it("does not cache a text that timed out, and caches a worker's answer", () => {
    const big = `a ${"x".repeat(9000)}`;
    let answer: ((r: { status: "ok"; blocks: MdBlock[] } | { status: "timeout" }) => void) | undefined;
    const pool: MarkdownPool = {
      parse: (_job, done) => {
        answer = done;
        return () => {};
      },
      dispose() {},
    };
    createRoot((dispose) => {
      const [text] = createSignal(big);
      const parsed = createParsedMarkdown(() => msg(text()), () => pool);
      answer?.({ status: "timeout" });
      expect(parsed().plain?.reason).toBe("timeout");
      dispose();
    });
    expect(markdownCache().size().entries).toBe(0);
    createRoot((dispose) => {
      const parsed = createParsedMarkdown(() => msg(big), () => pool);
      answer?.({ status: "ok", blocks: blocks("worker") });
      expect(parsed().blocks).toEqual(blocks("worker"));
      dispose();
    });
    expect(markdownCache().size().entries).toBe(1);
    // A hit comes back at once, with no round trip to the pool.
    expect(shownIn(() => msg(big)).blocks).toEqual(blocks("worker"));
  });
});
