// The access key a phone brings in the page's address: the pairing QR opens
// `<origin>/#key=<hex>`, so the phone signs in without typing it. The fragment never reaches the
// server. This module takes the key out of the address at once (`history.replaceState`), so it is
// not in the page's URL, its history entry or a later share of it, and hands it over once. It is
// never stored and never logged; the module keeps nothing between two calls. Run at boot, before any
// plugin code runs (main.tsx), so no page code sees the fragment.

import { isHexToken, trimmedLower } from "./hexText";

/** The fragment's name for the access key. */
export const HASH_KEY_NAME = "key";

/** The parts of the page's address this module reads and rewrites; tests pass fakes. */
export interface HashPlace {
  pathname: string;
  search: string;
  hash: string;
}

/** The pieces the function below uses; tests pass fakes. */
export interface HashKeyDeps {
  /** The page's address; by default `location`. */
  place?: HashPlace;
  /** Replaces the page's address without a new history entry; by default `history.replaceState`. */
  replace?: (url: string) => void;
}

/** Whether a fragment part is `key=…`, as `[name, value]`. */
function splitPart(part: string): [string, string] {
  const at = part.indexOf("=");
  return at < 0 ? [part, ""] : [part.slice(0, at), part.slice(at + 1)];
}

/**
 * Takes the access key out of the page's fragment (`#key=<32 to 128 hex>`, also among other
 * `&`-separated parts), removes it from the address, and returns it; null when the fragment holds
 * none. A `key` part that is not hex is removed too and gives null. Other fragment parts stay. The
 * key is returned once: a second call finds nothing. Never throws.
 */
export function takeHashKey(deps: HashKeyDeps = {}): string | null {
  const place = deps.place ?? (typeof location === "undefined" ? null : location);
  if (place === null || place.hash.length < 2) return null;
  const parts = place.hash.slice(1).split("&");
  let key: string | null = null;
  let found = false;
  const kept: string[] = [];
  for (const part of parts) {
    const [name, value] = splitPart(part);
    if (name !== HASH_KEY_NAME) {
      kept.push(part);
      continue;
    }
    found = true;
    const typed = trimmedLower(value);
    if (key === null && isHexToken(typed)) key = typed;
  }
  if (!found) return null;
  const rest = kept.length === 0 ? "" : `#${kept.join("&")}`;
  try {
    const replace = deps.replace ?? ((url: string) => { history.replaceState(history.state, "", url); });
    replace(`${place.pathname}${place.search}${rest}`);
  } catch {
    // The address could not be rewritten: the key is still used once, and the page never stores it.
  }
  return key;
}
