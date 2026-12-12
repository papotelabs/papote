// A search field kept in step with the address's `?q=` (wiki: URL format), as Settings › Marketplace
// has it: read from the address on load, Back, Forward and a keyword link; written back as one
// types, debounced, replacing the history entry, and at once on commit (Enter, leaving the field)
// so a link and Back carry what was typed. The address's own changes never undo typing: a write of
// ours comes back equal to the field.
//
// Call it in a component (or a root): its effect and timer are the owner's.

import { createEffect, createMemo, createSignal, on, onCleanup, type Accessor } from "solid-js";
import { queryParamOf } from "./query";

export interface SearchParamSync {
  /** The field's text. */
  query: Accessor<string>;
  /** The field's `?q=` value now: what a link that should restore this search carries. */
  carried: Accessor<string | null>;
  /** A keystroke: the field follows at once, the address after a pause. */
  type: (text: string) => void;
  /** Enter or leaving the field: a write still waiting is done now. */
  commit: () => void;
  /** Sets the field and the address at once (a Clear). */
  set: (text: string) => void;
}

export function createSearchParamSync(opts: {
  /** The address's `?q=`, reactive. */
  param: Accessor<string | null>;
  /** Writes `?q=` for `text` into the address, replacing the history entry. */
  write: (text: string) => void;
  /** How long typing pauses before the address follows. */
  debounceMs: number;
}): SearchParamSync {
  const [query, setQuery] = createSignal(opts.param() ?? "");
  let pending: ReturnType<typeof setTimeout> | undefined;
  const cancel = () => {
    if (pending !== undefined) clearTimeout(pending);
    pending = undefined;
  };
  const writeNow = () => {
    cancel();
    opts.write(query());
  };
  onCleanup(cancel);
  const carried = createMemo(() => queryParamOf(query()));
  // Address → field: Back and Forward, a keyword link. Our own writes match the field already.
  createEffect(on(opts.param, (q) => {
    if (q === queryParamOf(query())) return;
    cancel();
    setQuery(q ?? "");
  }, { defer: true }));
  return {
    query,
    carried,
    type: (text) => {
      setQuery(text);
      cancel();
      pending = setTimeout(writeNow, opts.debounceMs);
    },
    commit: () => { if (pending !== undefined) writeNow(); },
    set: (text) => {
      setQuery(text);
      writeNow();
    },
  };
}
