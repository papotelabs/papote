// The rule for a press that answers for the person (a card's answer, a setting that widens what a
// plugin may do, a menu item, a palette row): once plugin code has run in the window (a page view or
// a `ui` module, as the consent layer reads it), the press counts only when it is the person's, as
// the recorder taken at boot saw it (api/trustedInput.ts): never a script's `click()`,
// `dispatchEvent`, or a direct call of a handler with a made-up event. Before any plugin code ran,
// there is no one to fake it, so every press counts.
//
// Three layers apply it:
// - a guard on the document for every press zone (Settings, dialogs, cards, menus, the palette,
//   toasts, the agent panel, the consent layer's host): a script's event there is dropped before any
//   handler hears it;
// - the library's buttons and menu items in a zone, and the palette's rows: a handler called
//   directly with something the browser did not dispatch does nothing;
// - the connection: what widens approval is not sent without the person's press (api/approvalSends.ts),
//   whoever calls the handlers or the actions.

import { nativeAddEventListener } from "../../api/guard";
import { aimedAtZone, dropEvent, inPressZone, pressCounts } from "../../api/trustedInput";

export { pressCounts } from "../../api/trustedInput";

/**
 * Whether a press on `el` (a library button or menu item) is refused: `el` is in a press zone and
 * `event` is not the person's press on it. A control in the consent layer's closed root is judged by
 * the layer (consentGuard.ts), before it hears the press, with more checks.
 */
export function pressRefused(event: unknown, el: Element | undefined): boolean {
  if (el === undefined || !inPressZone(el)) return false;
  if (typeof ShadowRoot !== "undefined" && el.getRootNode() instanceof ShadowRoot) return false;
  return !pressCounts(event, el);
}

const EVENTS = ["click", "auxclick", "contextmenu", "keydown", "beforeinput", "input", "change", "submit"] as const;

/** Whether the guard drops `event`: aimed at a press zone, outside a plugin view, and not the person's. */
export function zonePressRefused(event: Event): boolean {
  return aimedAtZone(event) && !pressCounts(event);
}

/**
 * Drops, before any handler hears it, a script's press, key, menu or field event in a press zone
 * while plugin code shares the window: levels, grants, Always deny, risk sizes, secrets and card
 * answers change only by the person's own press. Listens until `signal` aborts.
 */
export function guardZonePresses(signal: AbortSignal, target: EventTarget = document): void {
  for (const type of EVENTS) {
    nativeAddEventListener(
      target,
      type,
      (event) => { if (zonePressRefused(event)) dropEvent(event); },
      { capture: true, signal },
    );
  }
}
