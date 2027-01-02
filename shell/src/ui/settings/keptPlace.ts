// What a Settings page shows, in its own address parameter (`?preset=`, `?level=`), brought back
// when the page opens again without it: a switch of Settings page drops the parameters of the last
// one, so each is mirrored into a kept value while its page is on screen (state/kept.ts) and put
// back into the address, before the first draw, when the page opens without it.

import { createEffect, on, untrack, type Accessor } from "solid-js";
import { currentPlace, navigate } from "../../state/router";
import { queryString } from "../../state/routes";

/** One kept value per id, as a kept store answers it. */
export interface KeptById<T> {
  get(id: string): T;
  set(id: string, value: T): void;
}

/** The address's `name` parameter as it stands (tracked); null when absent. */
export function queryParam(name: string): string | null {
  return new URLSearchParams(currentPlace().search).get(name);
}

/** The address with its `name` parameter set to `value`, or removed (null); the rest kept. */
export function withQueryParam(name: string, value: string | null): string {
  const { pathname, search } = untrack(currentPlace);
  const params = new URLSearchParams(search);
  if (value === null) params.delete(name);
  else params.set(name, value);
  return `${pathname}${queryString(params)}${window.location.hash}`;
}

/** Puts `value` in the address's `name` parameter (null removes it): a new history entry unless `replace`. */
export function showParam(name: string, value: string | null, replace = false): void {
  navigate(withQueryParam(name, value), { replace });
}

/**
 * The address's `name` parameter, kept in `kept` under `id()` ("" for none) while the page is on
 * screen, and put back (replacing the history entry) when the page opens without it; when its id
 * changes (another workspace), the new id's kept value replaces it. Call it while the page's
 * component builds: the address is right before it draws.
 * A kept value naming something gone is the page's to drop (`showParam(name, null, true)`).
 */
export function useKeptParam(name: string, kept: KeptById<string>, id: Accessor<string>): Accessor<string | null> {
  const path = untrack(currentPlace).pathname;
  const restore = (key: string) => {
    const value = kept.get(key);
    if (value !== "" && queryParam(name) === null) showParam(name, value, true);
  };
  let last = untrack(id);
  untrack(() => { restore(last); });
  createEffect(on([() => queryParam(name), id], ([value, key]) => {
    // The page is going: the next page's address is not this page's choice.
    if (untrack(currentPlace).pathname !== path) return;
    if (key !== last) {
      // Another workspace on the same page: its own place, nothing of the last one's.
      last = key;
      const next = kept.get(key);
      if ((value ?? "") !== next) { showParam(name, next === "" ? null : next, true); return; }
    }
    kept.set(key, value ?? "");
  }));
  return () => queryParam(name);
}
