// The words of a web link the person follows (state/external.ts). English catalogue in the pattern of
// showLinkStrings.ts (the shell has no i18n layer yet).

import { catalogue } from "./catalog";

const EN = {
  /** After the address in the tooltip of an `http:` link (wiki: Automated notes, "Links in a note"). */
  "notEncrypted": "not encrypted",
  /** The toast of a link a remote server's text gave that points at this computer or its network. */
  "local.title": "Link not opened",
  "local.detail": "The link points at this computer or its network, but the server is another machine, so it is not what the link meant.",
  /** The toast of a link the Browser tab could not open, in a browser once the click can no longer open a window. */
  "fallback.title": "The Browser tab could not open the link",
  "fallback.action": "Open in the system browser",
} as const;

export type ExternalStringKey = keyof typeof EN;

/** The text of `key`. */
export const xt = catalogue(EN).t;
