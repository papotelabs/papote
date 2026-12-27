// Whether the consent cards move to their own layer (ConsentLayer.tsx), and which cards move. While a
// power plugin changes the interface or a page-runtime view is mounted, plugin code shares the
// window with the shell: the cards that ask the person's consent, and the secret card's value, are
// then drawn in a closed shadow root in the top layer rather than in the transcript, which a plugin
// may replace or read (wiki: Plugin sandbox › The line). Off in safe mode, where neither can be on.

import type { Card } from "@bindings/Card";
import { pageViewsMounted, pluginCodeRan } from "../../state/pageViews";
import { takeoverActive } from "../../state/takeover";

/** The core kinds that ask the person's consent, or hold a secret's value. */
const CONSENT_KINDS: ReadonlySet<string> = new Set(["add-plugin", "confirmation", "permission-refused", "link-mcp", "secret"]);

/**
 * Whether plugin code shares the window now, or has run in it since it loaded (a page view or a
 * `ui` module, even one gone since), so the consent cards go to their layer; reactive. Once on
 * through code that ran, it stays on until reload.
 */
export function consentLayerOn(): boolean {
  return takeoverActive() || pageViewsMounted() > 0 || pluginCodeRan();
}

/**
 * Whether the card is drawn by the consent layer while it is on: a core consent card that still
 * waits for its answer, and every secret card (it waits for nobody, but Show writes the value into
 * the card). A settled consent card stays in the transcript.
 */
export function waitsInLayer(card: Card): boolean {
  if (card.owner !== "papote" || !CONSENT_KINDS.has(card.kind)) return false;
  return card.kind === "secret" || card.status === "pending";
}
