// The last plugin part of the address of each tab, for the session (wiki: URL format, "A plugin's
// part of the address", Remembered): a header tab leads back to it, so Files returns to its open
// file. Kept in memory only; a reload starts afresh.

import { createStore } from "solid-js/store";
import { tabHref, type PluginQuery } from "./pluginAddress";

interface TabPlace {
  path: string[];
  query: PluginQuery;
}

const [places, setPlaces] = createStore<Record<string, TabPlace | undefined>>({});

const keyOf = (slug: string, segment: string) => `${slug}/${segment}`;

/** Keeps where tab `segment` of `slug` stands now. */
export function rememberTabPlace(slug: string, segment: string, path: readonly string[], query: PluginQuery): void {
  setPlaces(keyOf(slug, segment), { path: [...path], query: { ...query } });
}

/** The address a header tab leads to: where it was last left, with the open conversation. Reactive. */
export function tabPlaceHref(slug: string, segment: string, conversation: string | null): string {
  const place = places[keyOf(slug, segment)];
  const search = conversation ? `?c=${encodeURIComponent(conversation)}` : "";
  return tabHref(slug, segment, place?.path ?? [], place?.query ?? {}, search);
}
