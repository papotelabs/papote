// The words of a `show:` link (wiki: Show links): its chip's tooltip and the notice when the
// element is not found. The shell has no i18n layer yet (wiki: UI component guidelines, "What
// exists"), so this is their English catalogue: named placeholders.

import { catalogue } from "./catalog";

const EN = {
  "chip.title": "Shows where it is: {link}",
  "missing": "Opened {where}, but the element was not found: it may be hidden or this version of the page changed.",
  "home": "Home",
} as const;

export type ShowLinkStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const sl = catalogue(EN).t;
