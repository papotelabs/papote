// A conversation list's search field, shown or not (Dock.tsx's magnifying glass, ListTools.tsx's
// field): closed at first, it opens on the button and takes the focus; closing it empties the
// query at once, so a hidden query never keeps filtering the list, and leaves the states and tags
// alone. Each place keeps its own query (state/conversationFilter.ts), not this: when the place
// changes, the field is open when that place's query is not empty, closed otherwise. The typing
// pause lives here too (frontend performance principle 7): a pause still running applies to the
// place it was typed in, even once the place changed.

import { createEffect, createSignal, createUniqueId, on, onCleanup } from "solid-js";
import type { ListFilter } from "../../state/conversationFilter";

/** How long the list waits after the last key before it filters. */
export const SEARCH_PAUSE_MS = 120;

/** One list's search: made by its ConversationList, read by its button and by ListTools. */
export type ListSearch = ReturnType<typeof createListSearch>;

export function createListSearch(filter: () => ListFilter) {
  const [open, setOpen] = createSignal(filter().query() !== "");
  /** The field's box, which the button controls. */
  const fieldId = `cv-search-${createUniqueId()}`;
  let button: HTMLElement | undefined;
  let field: HTMLInputElement | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** The filter a pause waits to apply to: the one typed in, even once the place changed. */
  let pending: ListFilter | undefined;
  /** Applies the query a pause waits on now, to its own place. */
  const flush = () => { clearTimeout(timer); pending?.applyQuery(pending.query()); pending = undefined; };
  // Another place: its own query says whether its field shows. Nothing is cleared: each place keeps its own.
  createEffect(on(filter, (f) => { setOpen(f.query() !== ""); }, { defer: true }));
  onCleanup(flush);
  /** Empties the query and filters at once, with no pause; the states and tags stay. */
  const empty = () => {
    flush();
    filter().setQuery("");
    filter().applyQuery("");
  };
  const show = () => {
    setOpen(true);
    field?.focus();
  };
  /** Closes the field, its query emptied, the focus back on the button when `refocus`. */
  const hide = (refocus: boolean) => {
    empty();
    setOpen(false);
    if (refocus) button?.focus();
  };
  return {
    open,
    fieldId,
    /** The button's element, where the focus goes once the field closes. */
    buttonRef: (el: HTMLElement) => { button = el; },
    fieldRef: (el: HTMLInputElement) => { field = el; },
    /** The button: opens the field and focuses it, or closes it and empties its query. */
    toggle: () => { if (open()) hide(false); else show(); },
    /** A key typed: the field echoes it at once, the list follows after the pause. */
    type: (value: string) => {
      if (pending !== filter()) flush();
      filter().setQuery(value);
      clearTimeout(timer);
      pending = filter();
      timer = setTimeout(flush, SEARCH_PAUSE_MS);
    },
    /** Escape in the field: empties it when it holds text, else closes it and goes back to the button. */
    escape: () => {
      if (filter().query() === "") hide(true);
      else empty();
    },
    /** The field's clear button: the query emptied at once, the focus back in the field. */
    wipe: () => { empty(); field?.focus(); },
    /** Clear: the query, the states and the tags, at once (a pending pause must not bring the query back). */
    clear: () => {
      flush();
      filter().clear();
      // Clear leaves with the filters: the focus goes to the field, or the button when it is closed, rather than nowhere.
      if (open()) field?.focus();
      else button?.focus();
    },
  };
}
