// `show:` links (wiki: Show links, "The link"): `show:<route>#<anchor>`, the link an agent copies
// from `papote.find_place` to answer "where is the button to do x". The shell reads it here, with
// no `link.resolve` and no cache; state/showFollow.ts opens it and rings the anchor. Pure.
//
// - `route`: an in-app route, checked as a status item's link is (state/statusLink.ts), `/` alone
//   (Home) included; it may carry a query but never `c`, the open conversation the shell keeps.
// - `#<anchor>`: optional, `[A-Za-z0-9._-]`, 1 to 80 characters; a second `#` makes it invalid.
// - The whole link: at most SHOW_LINK_MAX characters, no control character.

import { statusLinkRoute } from "./statusLink";

/** The scheme, as the core reserves it. */
export const SHOW_SCHEME = "show";
/** Longest `show:` link read (the core's `LINK_MAX`). */
export const SHOW_LINK_MAX = 2048;

/** A `show:` link, read: where to go, and the element to ring there (null: only go). */
export interface ShowLink {
  route: string;
  anchor: string | null;
}

const PREFIX = /^show:/i;
const ANCHOR = /^[A-Za-z0-9._-]{1,80}$/;
// eslint-disable-next-line no-control-regex
const CONTROL = /[\u0000-\u001f\u007f]/;

/** Whether `link` is written with the `show:` scheme, valid or not. */
export function isShowScheme(link: string): boolean {
  return PREFIX.test(link);
}

/** Whether `route`'s query names the open conversation (`c`), which a `show:` link never carries. */
function carriesConversation(route: string): boolean {
  const q = route.indexOf("?");
  return q >= 0 && new URLSearchParams(route.slice(q + 1)).has("c");
}

/** `link` read as a `show:` link; null when it is not one or breaks a rule (it then stays text). */
export function parseShow(link: string): ShowLink | null {
  if (link.length > SHOW_LINK_MAX || CONTROL.test(link) || !isShowScheme(link)) return null;
  const rest = link.slice(SHOW_SCHEME.length + 1);
  const hash = rest.indexOf("#");
  const route = hash < 0 ? rest : rest.slice(0, hash);
  const anchor = hash < 0 ? null : rest.slice(hash + 1);
  if (anchor !== null && !ANCHOR.test(anchor)) return null;
  if (route !== "/" && statusLinkRoute(route) === null) return null;
  if (carriesConversation(route)) return null;
  return { route, anchor };
}

/** An anchor in words: `approval-levels` → `approval levels`; a plugin's `runner.add-script` → `add script`. */
function anchorWords(anchor: string): string {
  const own = anchor.slice(anchor.lastIndexOf(".") + 1);
  return own.replace(/[-_]+/g, " ").trim();
}

/** The last item that is not empty, if any (`findLast` is not in the shell's `lib`). */
function lastNonEmpty(items: string[]): string | undefined {
  for (let i = items.length - 1; i >= 0; i--) {
    if (items[i] !== "") return items[i];
  }
  return undefined;
}

/** The route's last path segment, decoded when it can be: `/settings/agents?ws=dev` → `agents`. */
function lastSegment(route: string): string {
  const path = route.split("?")[0] ?? route;
  const last = lastNonEmpty(path.split("/"));
  if (last === undefined) return route;
  try {
    return decodeURIComponent(last);
  } catch {
    return last;
  }
}

/** What a chip with no label shows: the anchor's words, else the route's last segment. */
export function showLabel(show: ShowLink): string {
  const words = show.anchor === null ? "" : anchorWords(show.anchor);
  return words !== "" ? words : lastSegment(show.route);
}

/** Where `show` leads, as the address bar holds it: the route, the anchor as its fragment. Without `c`: the caller keeps it. */
export function showAddress(show: ShowLink): string {
  return show.anchor === null ? show.route : `${show.route}#${show.anchor}`;
}
