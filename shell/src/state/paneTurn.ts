// A tab's pane and its page take turns in a narrow work area (under 40rem, ui/plugins/Panes.tsx's
// PANE_TURNS_BELOW): the pane fills it, or the page does, never one stacked above the other.
// Wider, both stand side by side and the turn is kept, unused, for the next narrow moment.
//
// The turn follows the address and what the person chose (ui/frame/WorkArea.tsx applies it):
// - a tab opened, or an address moved under it, naming a file (a path) shows the page; nothing
//   opened (no path), the list;
// - a pane's view moving the address to a path (a file chosen in Changes or Review) shows the page,
//   even the path already shown; a pane's view that only stages, ticks or filters moves nothing;
// - the page's button back, the open pane's rail button, and a page's view naming a pane of the tab
//   in its route (`?pane=<plugin>:<id>`: the Git plugin's "Show the list of files") show the list.
// Nothing new on the wire: a view says it opens the page by `navigate`, as it already does.

import { createSignal } from "solid-js";
import { NO_PANE } from "../plugins/contributions";
import { parsePane } from "./routes";

export type PaneTurn = "list" | "page";

const [turn, setTurn] = createSignal<PaneTurn>("list");

/** What a narrow work area shows beside the pane's rail: the pane's list or the page. */
export const paneTurn = turn;

export function setPaneTurn(next: PaneTurn): void {
  setTurn(next);
}

/** The turn an address gives a tab: a path names what is opened, so the page; none, the list. Pure. */
export function turnOfPath(path: readonly string[]): PaneTurn {
  return path.length > 0 ? "page" : "list";
}

/**
 * Whether a view's `navigate` route names a pane of the tab (`?pane=<plugin>:<id>`, not `none`):
 * the view asks for that pane's list. A route that does not read as an address names none. Pure.
 */
export function routeNamesPane(route: string | undefined, base: string): boolean {
  if (route === undefined) return false;
  let url: URL;
  try {
    url = new URL(route, base);
  } catch {
    return false;
  }
  const pane = parsePane(url.searchParams.get("pane"));
  return pane !== null && pane !== NO_PANE;
}
