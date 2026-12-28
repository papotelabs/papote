// The blocks of Markdown jobs already parsed, so a conversation opened again does not parse its
// messages again. Least recently used first out, bounded by entries and by the characters of the
// texts kept. Keyed by the whole job: a Map by text (never copied into a key), holding one entry
// per combination of the job's other fields. The blocks are shared by every surface: nothing
// mutates a block after the parse.

import type { MdBlock } from "./markdown";
import type { MarkdownJob } from "./markdownJob";

export interface BlockCache {
  /** The blocks cached for `job`, which become the most recently used; undefined when none. */
  get(job: MarkdownJob): MdBlock[] | undefined;
  /** Keeps `blocks` for `job`; a text longer than the character bound is not kept. */
  set(job: MarkdownJob, blocks: MdBlock[]): void;
  clear(): void;
  /** How many entries and characters of text are held. */
  size(): { entries: number; chars: number };
}

/** Every field of the job but its text, as one string. */
function fieldsKey(job: MarkdownJob): string {
  return JSON.stringify({ ...job, text: undefined });
}

/** A cache of at most `maxEntries` entries and `maxChars` characters of text. */
export function createBlockCache(maxEntries: number, maxChars: number): BlockCache {
  // Insertion order is recency order: a use deletes then sets again.
  const texts = new Map<string, Map<string, MdBlock[]>>();
  let entries = 0;
  let chars = 0;

  const evict = () => {
    while (entries > maxEntries || chars > maxChars) {
      const oldest = texts.entries().next();
      if (oldest.done) return;
      const [text, variants] = oldest.value;
      texts.delete(text);
      entries -= variants.size;
      chars -= text.length;
    }
  };

  return {
    get(job) {
      const variants = texts.get(job.text);
      const blocks = variants?.get(fieldsKey(job));
      if (variants === undefined || blocks === undefined) return undefined;
      texts.delete(job.text);
      texts.set(job.text, variants);
      return blocks;
    },
    set(job, blocks) {
      if (job.text.length > maxChars) return;
      const key = fieldsKey(job);
      let variants = texts.get(job.text);
      if (variants === undefined) {
        variants = new Map();
        chars += job.text.length;
      } else {
        texts.delete(job.text);
      }
      if (!variants.has(key)) entries += 1;
      variants.set(key, blocks);
      texts.set(job.text, variants);
      evict();
    },
    clear() {
      texts.clear();
      entries = 0;
      chars = 0;
    },
    size: () => ({ entries, chars }),
  };
}

/** Entries kept for the whole page. */
export const CACHE_MAX_ENTRIES = 300;
/** Characters of text kept for the whole page. */
export const CACHE_MAX_CHARS = 4_000_000;

const pageCache = createBlockCache(CACHE_MAX_ENTRIES, CACHE_MAX_CHARS);

/** The cache every Markdown surface of the page shares. */
export function markdownCache(): BlockCache {
  return pageCache;
}
