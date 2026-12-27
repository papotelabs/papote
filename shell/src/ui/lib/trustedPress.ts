// The rule for a press that answers for the person (a card's answer, a setting that widens what a
// plugin may do): once plugin code has run in the window (a page view or a `ui` module, as the
// consent layer reads it), the press counts only when the browser made it (`isTrusted`), never a script's `click()` or
// `dispatchEvent`. Before any plugin code ran there is no one to fake it, so every press counts.
//
// Two places apply it: the library's buttons inside a card (`cardPressRefused`), and a guard on the
// document for the Settings page and the dialogs (`guardSettingsPresses`).

import { nativeAddEventListener } from "../../api/guard";
import { pluginCodeRan } from "../../state/pageViews";

/**
 * Whether a press made by `event` counts now. Plugin code runs in the window only through a page
 * view or a `ui` module, and either marks it for good (state/pageViews.ts): the same mark that
 * keeps the consent layer on (consent/consentMode.ts).
 */
export function pressCounts(event: Event): boolean {
  return event.isTrusted || !pluginCodeRan();
}

/**
 * Whether a press on a button inside a card (`data-card`) is refused: made by a script, while
 * plugin code shares the window. A card in the consent layer's closed root is judged by the layer
 * (consentGuard.ts), before the card hears the press, with more checks.
 */
export function cardPressRefused(event: Event): boolean {
  const button = event.currentTarget;
  if (!(button instanceof Element) || event.isTrusted) return false;
  if (typeof ShadowRoot !== "undefined" && button.getRootNode() instanceof ShadowRoot) return false;
  return button.closest("[data-card]") !== null && !pressCounts(event);
}

/** What the guard watches: Settings' page, and any dialog (Settings opens its confirmations in them). */
const GUARDED = "#settings, [data-dialog]";
/** A plugin's page view in the window, whose own script may press its own controls. */
const PLUGIN_VIEW = '[data-view-runtime="page"]';
const EVENTS = ["click", "change", "input", "submit"] as const;

/** Whether an untrusted event on `target` is one the guard drops. */
export function settingsPressRefused(event: Event): boolean {
  const target = event.target;
  if (!(target instanceof Element) || event.isTrusted) return false;
  return target.closest(GUARDED) !== null && target.closest(PLUGIN_VIEW) === null && !pressCounts(event);
}

/**
 * Drops, before any handler hears it, a script's click, change, input or submit on Settings or on
 * a dialog while plugin code shares the window: levels, grants, Always deny, risk sizes and
 * secrets change only by the person's own press. Listens until `signal` aborts.
 */
export function guardSettingsPresses(signal: AbortSignal, target: EventTarget = document): void {
  for (const type of EVENTS) {
    nativeAddEventListener(
      target,
      type,
      (event) => {
        if (!settingsPressRefused(event)) return;
        event.preventDefault();
        event.stopImmediatePropagation();
      },
      { capture: true, signal },
    );
  }
}
