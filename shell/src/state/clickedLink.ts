// The one fact the Browser tab's view is told of a click: `clickedLink`, the address the person
// clicked, in its context for the one navigation that click made (state/webLinks.ts marks it;
// PluginTabPage hands it to the view's runtime, which delivers it once). An address that arrives
// any other way (typed, a query, a message's route link, a view's `navigate`, a reload, Back or
// Forward) carries none, so the view waits for Enter before it loads it signed in as the person.
//
// Only the shell marks a click, right after the navigation it made: the mark holds while the
// address stays where that navigation led, and goes once delivered or once the address moves.

import { createEffect, createRoot, createSignal, on, untrack } from "solid-js";
import type { PluginQuery } from "./pluginAddress";
import { currentAddress } from "./router";

interface Click {
  workspace: string;
  plugin: string;
  /** The address as the tab's `open` parameter holds it. */
  url: string;
  /** Where the navigation led (path and query): the mark holds only there. */
  address: string;
}

const [pending, setPending] = createSignal<Click | null>(null);

// A move of the address away from where the click led drops the mark (Back, Forward, any link).
createRoot(() => {
  createEffect(on(currentAddress, (address) => {
    const p = untrack(pending);
    if (p !== null && p.address !== address) setPending(null);
  }, { defer: true }));
});

/**
 * The person clicked `url` and the shell has just gone to `plugin`'s tab in `workspace` for it:
 * marked for that tab's view, at the address as it stands now. Call it after `navigate`, in the
 * same `batch`, so the view hears the new address and the click together.
 */
export function markClicked(workspace: string, plugin: string, url: string): void {
  setPending({ workspace, plugin, url, address: untrack(currentAddress) });
}

/** The `clickedLink` a tab view of `plugin` in `workspace` showing `query` is owed now, or null. Tracks. */
export function clickedLinkFor(workspace: string, plugin: string, query: PluginQuery): string | null {
  const p = pending();
  if (p === null || p.workspace !== workspace || p.plugin !== plugin) return null;
  if (!Object.hasOwn(query, "open") || query.open !== p.url || currentAddress() !== p.address) return null;
  return p.url;
}

/** The view was told `url`: its mark goes, so no later context, reload or runtime hears it again. */
export function clickDelivered(url: string): void {
  if (untrack(pending)?.url === url) setPending(null);
}
