// A place in the view's tree that holds one node or none (the banner, the page or the new-tab
// page, a menu, a dialog): `set` answers the records that put a node there or take it away.

import { insert, remove, type MutationRecord, type Parent, type WireElement } from "@papote/plugin/view";

export interface Slot {
  /** The records that replace what the slot holds by `node` (nothing: it empties). */
  set(node: WireElement | null): MutationRecord[];
  /** Whether a node is in the slot now. */
  filled(): boolean;
}

/** The slot at child `index` of `parent`. It must be the last child of its parent, or the only one. */
export function slot(parent: Parent, index: number): Slot {
  let held = false;
  return {
    set(node) {
      const out: MutationRecord[] = [];
      if (held) out.push(remove(parent, index));
      held = node !== null;
      if (node !== null) out.push(insert(parent, index, node));
      return out;
    },
    filled: () => held,
  };
}
