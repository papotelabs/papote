// The last plugin part of the address of each tab, and its open left pane (wiki: URL format, "A
// plugin's part of the address", Remembered): a header tab leads back to it, so Files returns to
// its open file, with the pane it had. Kept per workspace and tab (`host.tabPlace`, kept.ts), so a
// restart finds every tab where it was left, not only the one on screen.
//
// Never kept: a place whose path or query names a secret conversation, or one whose status no list
// tells yet, or whose query holds a web address (`?open=<url>`: it stays in memory for the
// session), nor a place too long to be worth an address. A kept pane that the tab no longer has is
// corrected when the tab is next shown (WorkArea.tsx); a kept path the tab does not know is the
// view's to fall back from, as any address it is given.

import { createStore } from "solid-js/store";
import { keptStore } from "./kept";
import { CONVERSATION_ID, parsePane, queryString } from "./routes";
import { checkPath, checkQuery, tabHref, type PluginQuery } from "./pluginAddress";
import { secretStatus } from "./secretConversation";
import { serverKeyPrefix } from "./serverStorage";
import { isWebAddress } from "./webAddressParams";

export interface TabPlace {
  path: string[];
  query: PluginQuery;
  /** The tab's left pane, `?pane` (`<plugin>:<id>` or `none`); absent: the first. */
  pane?: string;
}

/** Tabs whose place is kept at most, over every workspace; the least recently left go first. */
export const MAX_TAB_PLACES = 100;
/** A place whose address is longer is not kept (as placeMemory.ts's `keptAddress`). */
export const MAX_TAB_PLACE_CHARS = 4096;

/** A stored place, checked as an address is: null for anything else. */
export function readTabPlace(value: unknown): TabPlace | undefined {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return undefined;
  const v = value as Record<string, unknown>;
  const path = checkPath(v.path);
  const query = checkQuery(v.query);
  if (path === null || query === null) return undefined;
  if (v.pane === undefined) return { path, query };
  const pane = typeof v.pane === "string" ? parsePane(v.pane) : null;
  return pane === null ? undefined : { path, query, pane };
}

const kept = keptStore<TabPlace | null>("host.tabPlace", null, readTabPlace, { scope: "workspace", max: MAX_TAB_PLACES });

/** Places that may not be stored (a secret conversation in them), for this page only, by server. */
const [secretPlaces, setSecretPlaces] = createStore<Record<string, TabPlace | undefined>>({});

const idOf = (slug: string, segment: string) => `${slug}/${segment}`;
const memoryKey = (id: string) => `${serverKeyPrefix("ui")}${id}`;

/**
 * What a place's texts say of it: `secret` when a conversation id in them is known secret;
 * `unknown` when one's status no list tells yet (a reload, before the lists came), or a query value
 * holds a web address (`?open=<url>`, a clicked link, until its view clears it); else `clear`.
 */
function secrecyOf(path: readonly string[], query: PluginQuery): "secret" | "unknown" | "clear" {
  const values = Object.values(query);
  let unknown = values.some(isWebAddress);
  for (const text of [...path, ...values]) {
    for (const token of text.match(/\bc_[0-9A-Za-z]+\b/g) ?? []) {
      if (!CONVERSATION_ID.test(token)) continue;
      const status = secretStatus(token);
      if (status === true) return "secret";
      if (status === undefined) unknown = true;
    }
  }
  return unknown ? "unknown" : "clear";
}

/**
 * Whether a plugin's part of the address may not be stored: it may name a secret conversation
 * (known secret, or not known yet), or its query holds a web address.
 */
export function placeNamesSecret(path: readonly string[], query: PluginQuery): boolean {
  return secrecyOf(path, query) !== "clear";
}

/** Keeps where tab `segment` of `slug` stands now, and its open pane (`?pane`, null when absent). */
export function rememberTabPlace(slug: string, segment: string, path: readonly string[], query: PluginQuery, pane: string | null = null): void {
  const checkedPane = pane === null ? null : parsePane(pane);
  const place: TabPlace = { path: [...path], query: { ...query }, ...(checkedPane === null ? {} : { pane: checkedPane }) };
  const id = idOf(slug, segment);
  const secrecy = secrecyOf(place.path, place.query);
  if (secrecy === "clear" && tabHref(slug, segment, place.path, place.query).length <= MAX_TAB_PLACE_CHARS) {
    setSecretPlaces(memoryKey(id), undefined);
    kept.set(id, place);
    return;
  }
  setSecretPlaces(memoryKey(id), place);
  // A status not known yet, or a web address the view clears a moment later, leaves the stored
  // place as it is (after a reload it is nearly always this very place); a secret or too long
  // one must not let an older place come back after a restart.
  if (secrecy !== "unknown") kept.forget(id);
}

/** Where tab `segment` of `slug` was last left; null when never (or not kept). Reactive. */
export function tabPlace(slug: string, segment: string): TabPlace | null {
  const id = idOf(slug, segment);
  return secretPlaces[memoryKey(id)] ?? kept.get(id);
}

/**
 * The address a header tab leads to: where it was last left, with its pane, the open conversation
 * and the worktree viewed in `slug` (`viewWorktree(slug)`, null for another workspace's). Reactive.
 */
export function tabPlaceHref(slug: string, segment: string, conversation: string | null, worktree: string | null = null): string {
  const place = tabPlace(slug, segment);
  const params = new URLSearchParams();
  if (conversation) params.set("c", conversation);
  if (worktree) params.set("wt", worktree);
  if (place?.pane !== undefined) params.set("pane", place.pane);
  return tabHref(slug, segment, place?.path ?? [], place?.query ?? {}, queryString(params));
}
