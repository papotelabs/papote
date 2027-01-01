// Where the person was, kept per machine in localStorage so Papote opens again on it after a
// restart: the last address of the window (`papote.place.last`: the page, its open conversation
// and panes) and, per workspace, the last address inside it (`papote.place.ws`), which the top
// bar's workspace name opens. The window's sessionStorage marks that this tab already opened, so
// a reload or a deliberate trip to Home is never turned back: only a fresh start at `/` is.

import { isRecord } from "../api/patch";
import { readStored, readStoredJson, tabStorage, writeStored } from "./browserStorage";
import { forgetKeptWorkspace } from "./kept";
import { addressWithoutSecret } from "./secretConversation";
import { SLUG, keepTab, workspaceHref } from "./routes";
import { withoutWebAddresses } from "./webAddressParams";

export const LAST_PLACE_KEY = "papote.place.last";
export const WORKSPACE_PLACES_KEY = "papote.place.ws";
/** Most workspaces whose last place is kept: the least recently left goes first (deleted ones fade out so). */
export const MAX_WORKSPACE_PLACES = 50;
/** sessionStorage: this tab already opened (a reload keeps it, a restart does not). */
const OPENED_KEY = "papote.place.opened";

/** An address of the app worth coming back to: in-app, path from the root, no scheme or host. */
export function keptAddress(value: unknown): string | null {
  if (typeof value !== "string" || value.length > 4096) return null;
  if (!value.startsWith("/") || value.startsWith("//") || value.includes("\\")) return null;
  return value;
}

/** The workspace an address is inside (`/w/<slug>…`); null for any other page. */
export function workspaceOfAddress(address: string): string | null {
  const m = /^\/w\/([^/?#]+)/.exec(address);
  if (!m?.[1]) return null;
  let slug: string;
  try {
    slug = decodeURIComponent(m[1]);
  } catch {
    return null;
  }
  return SLUG.test(slug) ? slug : null;
}

/** The stored per-workspace places, the unreadable ones left out. Pure. */
export function parseWorkspacePlaces(value: unknown): Record<string, string> {
  const out: Record<string, string> = {};
  if (!isRecord(value)) return out;
  for (const [slug, address] of Object.entries(value)) {
    const a = keptAddress(address);
    if (a !== null && workspaceOfAddress(a) === slug) out[slug] = a;
  }
  return out;
}

/**
 * At the window's first load: when Papote starts on Home (`/`) with nothing else asked, the
 * address goes back to where it was left. Runs before the router reads the address.
 */
export function restoreLastPlace(): void {
  const session = tabStorage();
  const opened = readStored(OPENED_KEY, session) !== null;
  writeStored(OPENED_KEY, "1", session);
  if (opened) return;
  const { pathname, search, hash } = window.location;
  if ((pathname !== "/" && pathname !== "/index.html") || search !== "" || hash !== "") return;
  const last = keptAddress(readStored(LAST_PLACE_KEY));
  if (last === null || last === "/") return;
  window.history.replaceState(window.history.state, "", last);
  restoredAtStart = last;
}

/** The address `restoreLastPlace` put in, until it is found stale or left; null otherwise. */
let restoredAtStart: string | null = null;

/**
 * The restored address names a workspace that no longer exists (a new data folder, old browser
 * storage): forgets it and tells the caller to go Home. False for any address the person chose.
 */
export function dropStaleRestore(): boolean {
  const restored = restoredAtStart;
  restoredAtStart = null;
  const stale = restored !== null && restored === window.location.pathname + window.location.search + window.location.hash;
  if (stale) {
    writeStored(LAST_PLACE_KEY, "/"); // restore ignores "/"
    // The workspace is gone: its own last place goes too.
    const slug = workspaceOfAddress(restored);
    if (slug !== null) {
      forgetWorkspacePlace(slug);
      forgetKeptWorkspace(slug);
    }
  }
  return stale;
}

/** Keeps `address` (path, query and fragment) as the last place, and its workspace's. */
export function rememberPlace(address: string): void {
  const given = keptAddress(address);
  // An address that opens a secret conversation is kept without it, and so is one whose
  // conversation is not known yet (a reload: the snapshots have not loaded); a parameter holding a
  // web address (the Browser tab's `open`, a clicked link) is never kept either.
  const a = given === null ? null : keptAddress(withoutWebAddresses(addressWithoutSecret(given, true)));
  if (a === null) return;
  writeStored(LAST_PLACE_KEY, a);
  const slug = workspaceOfAddress(a);
  if (slug === null) return;
  const places = parseWorkspacePlaces(readStoredJson(WORKSPACE_PLACES_KEY));
  const kept = Object.keys(places);
  if (kept.at(-1) === slug && places[slug] === a) return;
  // Most recent last: the slug moves to the end, and the oldest past the cap go.
  const order = [...kept.filter((k) => k !== slug), slug].slice(-MAX_WORKSPACE_PLACES);
  const next = new Map(order.map((k) => [k, k === slug ? a : (places[k] ?? "")]));
  writeStored(WORKSPACE_PLACES_KEY, JSON.stringify(Object.fromEntries(next)));
}

/** Forgets where the workspace `slug` was left: it is gone. */
export function forgetWorkspacePlace(slug: string): void {
  const places = parseWorkspacePlaces(readStoredJson(WORKSPACE_PLACES_KEY));
  if (!Object.hasOwn(places, slug)) return;
  const rest = Object.fromEntries(Object.entries(places).filter(([k]) => k !== slug));
  writeStored(WORKSPACE_PLACES_KEY, JSON.stringify(rest));
}

/** Where the workspace `slug` was last left (its tab, conversation, panes); null when never visited. */
export function lastWorkspacePlace(slug: string): string | null {
  const places = parseWorkspacePlaces(readStoredJson(WORKSPACE_PLACES_KEY));
  return Object.hasOwn(places, slug) ? (places[slug] ?? null) : null;
}

/** Where opening the workspace `slug` leads: where it was left, else its first tab. */
export function workspaceReturnHref(slug: string): string {
  return lastWorkspacePlace(slug) ?? workspaceHref(slug);
}

/**
 * Where a workspace card of Home leads: where the workspace was left, with `conversation` (the one
 * open, when it lives in that workspace) as its `c`; with no `conversation`, where it was left.
 * With no last place, the bare workspace address.
 */
export function workspaceCardHref(slug: string, conversation: string | null): string {
  if (conversation === null) return workspaceReturnHref(slug);
  const to = workspaceHref(slug, conversation);
  const last = lastWorkspacePlace(slug);
  if (last === null) return to;
  const here = new URL(last, "http://papote.invalid");
  return keepTab(to, { pathname: here.pathname, search: here.search });
}
