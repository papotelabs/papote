// Where a fold or a drawn block is in a Markdown document, to name what it keeps under the
// document's `keep` (useKept.ts): `fold3.` is the fourth `<details>`, `pre2.` the third fenced
// block with a language (a diagram's zoom, its "Show source" fold), counted in document order. A
// document whose text changed may count them otherwise: what was kept then belongs to another
// block, or to none.

import type { MdBlock } from "../../state/markdown";

/** A block's place in a kept document: the document's `keep` name, and `at`, the block's prefix of each part it keeps. */
export interface KeptAt {
  keep: string;
  at: string;
}

/** The place of each `<details>` and each fenced block with a language of `blocks`, found once per parse. */
export function keptPlaces(blocks: readonly MdBlock[]): WeakMap<MdBlock, string> {
  const out = new WeakMap<MdBlock, string>();
  let folds = 0;
  let fences = 0;
  const walk = (list: readonly MdBlock[]): void => {
    for (const b of list) {
      if (b.t === "details") {
        out.set(b, `fold${String(folds++)}.`);
        walk(b.children);
      } else if (b.t === "pre") {
        if (b.lang !== null) out.set(b, `pre${String(fences++)}.`);
      } else if (b.t === "quote" || b.t === "div" || b.t === "alert") {
        walk(b.children);
      } else if (b.t === "list") {
        for (const item of b.items) walk(item.blocks);
      }
    }
  };
  walk(blocks);
  return out;
}

/** A kept fold: open or closed. */
export const readOpen = (value: unknown): boolean | undefined => (typeof value === "boolean" ? value : undefined);
