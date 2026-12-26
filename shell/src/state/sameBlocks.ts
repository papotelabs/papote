// Structural equality for the blocks of a parsed Markdown text, so a re-parse can keep the
// identity of what did not change (parsedMarkdown.ts): `<For>` keys by object, and a new object
// is a DOM subtree thrown away and built again. Pure.

import type { MdBlock } from "./markdown";

/** Whether `a` and `b` hold the same plain JSON-like data: objects, arrays, strings, numbers, booleans, null. */
export function sameData(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;
  if (Array.isArray(a)) {
    if (!Array.isArray(b) || a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) if (!sameData(a[i], b[i])) return false;
    return true;
  }
  if (Array.isArray(b)) return false;
  const ka = Object.keys(a);
  if (ka.length !== Object.keys(b).length) return false;
  const rb = b as Record<string, unknown>;
  const ra = a as Record<string, unknown>;
  for (const k of ka) {
    if (!Object.prototype.hasOwnProperty.call(rb, k) || !sameData(ra[k], rb[k])) return false;
  }
  return true;
}

/**
 * `next`, with each block that equals the one at its index in `prev` replaced by that one.
 * Returns `prev` itself when every block is equal.
 */
export function keepBlocks(prev: MdBlock[], next: MdBlock[]): MdBlock[] {
  let changed = prev.length !== next.length;
  const out = next.map((b, i) => {
    const old = prev[i];
    if (old !== undefined && sameData(old, b)) return old;
    changed = true;
    return b;
  });
  return changed ? out : prev;
}
