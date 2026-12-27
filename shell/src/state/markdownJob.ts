// One Markdown text to parse, as data: what the worker (markdown.worker.ts) receives, and what
// the page parses itself when the text is small enough. The policies of markdown.ts hold
// functions, which cannot cross to a worker, so a job names its kind and plain arguments and
// `parseJob` builds the policy on whichever side runs it. Pure.

import { MAX_DOCUMENT, MAX_MARKDOWN, documentMarkdown, messageMarkdown, renderableMarkdown, type MdBlock } from "./markdown";
import type { MarkdownStream } from "./markdownTail";

export type MarkdownJob =
  /** A plugin's store page (`about`, `releaseNotes`): renderableMarkdown. */
  | { kind: "store"; text: string; aboutImages: readonly string[] }
  /** A document a view shows (`ui-markdown`): documentMarkdown. `path`: its own path in the workspace, for its images. `httpLinks`: `http:` links open too. */
  | { kind: "document"; text: string; headingOffset: number; wikiLinks: boolean; path?: string; httpLinks?: boolean }
  /** An agent's reply: messageMarkdown. */
  | { kind: "message"; text: string };

/** The blocks of `job`, as markdown.ts makes them. */
export function parseJob(job: MarkdownJob, stream?: MarkdownStream): MdBlock[] {
  switch (job.kind) {
    case "store":
      return renderableMarkdown(job.text, job.aboutImages);
    case "document":
      return documentMarkdown(job.text, job.headingOffset, job.wikiLinks, job.path, job.httpLinks === true);
    case "message":
      return messageMarkdown(job.text, stream);
  }
}

/** The longest text the job reads (markdown.ts cuts the rest). */
export function jobMax(job: MarkdownJob): number {
  return job.kind === "store" ? MAX_MARKDOWN : MAX_DOCUMENT;
}

/**
 * Longest text parsed on the page itself. Measured (Node, vitest): real Markdown costs about
 * 1.5 ms per KiB, so 8 KiB is about 13 ms.
 */
export const SYNC_MAX_CHARS = 8 * 1024;
/**
 * Most `[`, `*` and `_` in a text parsed on the page itself. The parser is quadratic on runs of
 * them (`_a*` 1,000 times, 3,000 characters: 82 ms; 4,000 times: 1.2 s), while 8 KiB of real
 * Markdown holds about 130. At this count the worst measured run takes about 20 ms.
 */
export const SYNC_MAX_DELIMITERS = 256;

/** Whether `text` is small and plain enough to parse on the page, without a worker. Linear, stops early. */
export function parsesInline(text: string): boolean {
  if (text.length > SYNC_MAX_CHARS) return false;
  let delimiters = 0;
  for (let i = 0; i < text.length; i++) {
    const c = text.codePointAt(i) ?? 0;
    // `[`, `*`, `_`
    if ((c === 0x5b || c === 0x2a || c === 0x5f) && ++delimiters > SYNC_MAX_DELIMITERS) return false;
  }
  return true;
}

/** Base time a worker parse may take before it is stopped and the text shown plain. */
export const PARSE_BUDGET_MS = 2_000;
/** Added per KiB of text: a real 512 KiB document (about 0.8 s here) keeps room on a slow machine. */
const BUDGET_MS_PER_KIB = 4;

/** How long a worker may parse `job`: 2 s, plus 4 ms per KiB (4 s at 512 KiB). A hostile text of that size takes minutes. */
export function parseBudget(job: MarkdownJob): number {
  return PARSE_BUDGET_MS + Math.ceil(Math.min(job.text.length, jobMax(job)) / 1024) * BUDGET_MS_PER_KIB;
}
