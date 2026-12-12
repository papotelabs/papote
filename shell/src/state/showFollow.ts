// Following a `show:` link (wiki: Show links, "What the shell does"): one handler for a message's
// chip, a card's text and a notification's button. It goes to the route keeping the open
// conversation, then rings the anchor anywhere in the document (the composer and Settings are
// outside the work area), with a notice when it is not drawn within RING_WAIT_MS.

import { currentSearch, navigate } from "./router";
import { keepConversation, ring } from "./links";
import { anchorSelector } from "./settingsAnchor";
import { showAddress, type ShowLink } from "./showLink";
import { sl } from "./showLinkStrings";
import { toasts } from "./toasts";

const owner = {};

/** The address a `show:` link opens from the address `search` stands at: `c` kept, the anchor as fragment. */
export function showHref(show: ShowLink, search: string): string {
  return keepConversation(showAddress(show), search);
}

/** Where a link went, as the not-found notice names it: the route's path, `Home` for `/`. */
export function showWhere(show: ShowLink): string {
  const path = show.route.split("?")[0] ?? show.route;
  return path === "/" || path === "" ? sl("home") : path;
}

/**
 * Opens `show`: navigates (an address already open is not pushed again) and rings its anchor
 * once drawn. Settings' own fragment effect may ring the same element: `ring` leaves an element
 * still ringed as it is, so it rings once.
 */
export function followShow(show: ShowLink): void {
  navigate(showHref(show, currentSearch()));
  const selector = show.anchor === null ? null : anchorSelector(show.anchor);
  if (selector === null) return;
  // After the page's own first scroll, as Settings rings its fragment.
  requestAnimationFrame(() => {
    ring(selector, null, () => {
      toasts.pushView(owner, "show", "Papote", { text: sl("missing", { where: showWhere(show) }), tone: "warning" }, null);
    });
  });
}
