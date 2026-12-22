// What the shell says where a plugin's page view or frame cannot be drawn because Papote runs in a
// browser tab: the server's policy there allows no frame, so none is ever made (state/frames.ts).
// English catalogue in the pattern of signInStrings.ts.

import { catalogue } from "./catalog";

const EN = {
  "view.title": "Not available in the browser",
  "view.text": "{plugin}'s view runs only in the Papote desktop app.",
  "frame.title": "Not available in the browser",
  "frame.text": "This embedded page opens only in the Papote desktop app.",
  "frame.refused": "Frames are not available in the browser.",
  /** The reason a replacement is told, so it shows the shell's own view. */
  "view.reason": "{plugin}'s view is not available in the browser.",
} as const;

export type BrowserModeKey = keyof typeof EN;

/** The text of `key`, with `{name}` put in from `values`. */
export const bmt = catalogue(EN).t;
