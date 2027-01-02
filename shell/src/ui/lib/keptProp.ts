// A prop the owner may set but most owners never track (a disclosure's `open`, a callout's
// details), kept under the owner's `keep` by the splitter's rule (Splitter.tsx): the owner's value
// is where it starts, the value the person set is kept and wins over it when drawn again, and a
// later change of the prop by the owner wins again and replaces what is kept. The owner echoing
// the person's own value back (a plugin view's bridge writes it in the tree) changes nothing.
// With no name, the owner's value alone is drawn, as if nothing were kept.

import { createEffect, on, untrack, type Accessor } from "solid-js";
import type { KeptRead } from "../../state/kept";
import { useKept } from "./useKept";

/**
 * The value to draw for the owner's prop `owners` kept under `keep`'s `part`, and the setter the
 * person's change calls (before the owner is told). `read` never answers null.
 */
export function useKeptProp<T>(keep: Accessor<string | undefined>, part: string, owners: Accessor<T>, read: KeptRead<T>): [Accessor<T>, (value: T) => void] {
  const [kept, setKept] = useKept<T | null>(keep, part, null, read);
  let seen = untrack(owners);
  // The value the person set last, which the owner may echo back.
  let set: { value: T } | null = null;
  createEffect(on(owners, (next) => {
    if (Object.is(next, seen)) return;
    seen = next;
    if (set === null || !Object.is(next, set.value)) setKept(null);
  }, { defer: true }));
  const value = (): T => {
    if (keep() === undefined) return owners();
    return kept() ?? owners();
  };
  return [value, (next) => {
    if (untrack(keep) === undefined) return;
    set = { value: next };
    setKept(next);
  }];
}
