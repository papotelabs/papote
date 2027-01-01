// Children kept by key (the strip's tabs, the new-tab page's sites): one node per key for as long
// as the key is listed, so the shell, which keys its widgets by node, keeps the focus and the state
// of the ones that stay. A draw updates what changed in place, inserts a key that came at its
// place, removes one that went, and moves (a fresh node) one whose place changed.

import { insert, remove, type ElementNode, type MutationRecord, type Parent } from "@papote/plugin/view";

export interface KeyedParts<T> {
  key(item: T): string;
  make(item: T): ElementNode;
  /** The records that bring `node`, drawn for `before` (`undefined`: nothing known, set it all), to `next`. */
  update(node: ElementNode, next: T, before: T | undefined): MutationRecord[];
}

export interface Keyed<T> {
  /** Appends to `out` the records that bring the children to `items`, in their order (a key listed twice counts once). */
  draw(out: MutationRecord[], items: readonly T[]): void;
  /** The next draw sets every node's props again (a new locale). */
  again(): void;
}

/** The children of `parent` from its child `first` on, one per key. */
export function keyedChildren<T>(parent: Parent, first: number, parts: KeyedParts<T>): Keyed<T> {
  const order: { key: string; node: ElementNode; item: T }[] = [];
  let stale = false;
  return {
    again: () => { stale = true; },
    draw(out, items) {
      const seen = new Set<string>();
      const wanted = items.filter((item) => { const k = parts.key(item); if (seen.has(k)) return false; seen.add(k); return true; });
      for (let i = order.length - 1; i >= 0; i -= 1) {
        if (seen.has(order[i]?.key ?? "")) continue;
        out.push(remove(parent, first + i));
        order.splice(i, 1);
      }
      wanted.forEach((item, i) => {
        const key = parts.key(item);
        const at = order.findIndex((o) => o.key === key);
        const here = order[at];
        if (at === i && here !== undefined) {
          out.push(...parts.update(here.node, item, stale ? undefined : here.item));
          here.item = item;
          return;
        }
        // Only a later place is possible: the places before `i` hold the keys before it.
        if (at > i) {
          out.push(remove(parent, first + at));
          order.splice(at, 1);
        }
        const node = parts.make(item);
        out.push(insert(parent, first + i, node));
        order.splice(i, 0, { key, node, item });
      });
      stale = false;
    },
  };
}
