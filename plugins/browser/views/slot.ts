// A place in the view's tree that holds one node or none (the banner, the page or the new-tab
// page, a menu, a dialog): `set` answers the records that put a node there or take it away.

import { insert, remove, type MutationRecord, type Parent, type WireElement } from "@papote/plugin/view";

export interface Slot {
  /** The records that replace what the slot holds by `node` (nothing: it empties). */
  set(node: WireElement | null): MutationRecord[];
  /** Whether a node is in the slot now. */
  filled(): boolean;
}

/**
 * Slots that share `parent`, in order after its `first` children, which stay: each call answers
 * the next slot. An empty slot leaves nothing in the tree (no box that would take room), so a
 * slot's place depends on the ones before it: send the records in the order the `set`s were called.
 */
export function slotsOf(parent: Parent, first: number): () => Slot {
  const held: boolean[] = [];
  return () => {
    const at = held.length;
    held.push(false);
    return {
      set(node) {
        const index = first + held.slice(0, at).filter(Boolean).length;
        const out: MutationRecord[] = [];
        if (held[at] === true) out.push(remove(parent, index));
        held[at] = node !== null;
        if (node !== null) out.push(insert(parent, index, node));
        return out;
      },
      filled: () => held[at] === true,
    };
  };
}

/** The slot at child `index` of `parent`. It must be the last child of its parent, or the only one. */
export function slot(parent: Parent, index: number): Slot {
  return slotsOf(parent, index)();
}
