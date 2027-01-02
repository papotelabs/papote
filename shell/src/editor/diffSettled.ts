// A `ui-diff` in `resolve` keeps the hunks the person settled with **Use b** (wiki: Diff widget).
// Use b takes b's lines into side a's copy, which is not a document: the copy is made again each
// time the diff is built (a tab switch, the split/inline width crossed, a layout, whitespace, wrap
// or language change), and the settled hunks came back. So a's copy is kept here, per b's
// document (the buffer resolved into) and per side a, as long as the document lives: used again
// only while side a reads the same text and b is the same load of its file. Memory only: b's
// unsaved buffer is not kept past a reload either (unsaved.ts restores its text, not the diff).

import type { Text } from "@codemirror/state";
import type { EditorDocument } from "./document";

/** Sides a kept per document: the least recently settled go first. */
export const SETTLED_PER_DOC = 8;

interface Settled {
  /** b's load it was made on (EditorDocument.generation). */
  generation: number;
  /** Side a as read when the copy was made. */
  base: Text;
  /** Side a's copy, the hunks settled with Use b in it. */
  settled: Text;
}

const kept = new WeakMap<EditorDocument, Map<string, Settled>>();

/**
 * Side a to draw: the copy kept for b's document and side `aKey` when it was made from this same
 * text `a` and the same load of b; else `a`.
 */
export function settledSideA(b: EditorDocument, aKey: string, a: Text): Text {
  const s = kept.get(b)?.get(aKey);
  return s?.generation === b.generation && s.base.eq(a) ? s.settled : a;
}

/** Side a's copy is `now`, made from `base`: kept when it differs, forgotten when it does not. */
export function keepSettledA(b: EditorDocument, aKey: string, base: Text, now: Text): void {
  let m = kept.get(b);
  if (now === base || now.eq(base)) {
    m?.delete(aKey);
    return;
  }
  if (!m) {
    m = new Map();
    kept.set(b, m);
  }
  m.delete(aKey);
  m.set(aKey, { generation: b.generation, base, settled: now });
  for (const key of m.keys()) {
    if (m.size <= SETTLED_PER_DOC) break;
    m.delete(key);
  }
}
