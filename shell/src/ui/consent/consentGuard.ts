// Whether a press on a consent card drawn by the consent layer is the person's own (wiki: Power
// plugins, The line). A press counts only when the browser made it (`isTrusted`),
// the control is really visible, and nothing covers it where it was pressed: inside the layer's
// closed root the control is the first thing under the point, and in the page the layer's host is.
// The checks use the browser's functions taken at boot (api/guard.ts), so plugin code that replaced
// them later is not asked. A guard, not a wall: it makes faking the person's answer hard and visible.
//
// The layer guards every press at one place, a capture listener on its closed root, before any
// card's own handler hears it: a refused press stops there, so no answer is sent, whichever card
// and whatever path (a button, a form) the answer would have taken.

import {
  nativeAddEventListener,
  nativeCheckVisibility,
  nativeElementsFromPoint,
  nativeShadowElementsFromPoint,
} from "../../api/guard";

/** What a refused press says in its card. */
export const PRESS_REFUSED = "This answer was not taken: something covered the card.";

/** The controls whose press is checked: those that can send an answer. */
const PRESSABLE = 'button, input[type="submit"], input[type="button"], a[href], summary';

/** What the checks ask the browser; the layer passes the boot-time functions, a test its own. */
export interface PressDeps {
  /** Whether the browser made the event (a person's press or key), not a script. */
  trusted(event: Event): boolean;
  /** `checkVisibility` with opacity, visibility and content-visibility. */
  visible(el: Element): boolean;
  /** What is under the point in the page, topmost first (the host for anything of the layer). */
  pageHit(x: number, y: number): Element[];
  /** What is under the point inside the layer's root, topmost first. */
  rootHit(x: number, y: number): Element[];
  /** The layer's host element. */
  host: Element;
}

/** The checks as the browser answers them, with the functions taken at boot. */
export function nativePressDeps(host: Element, root: ShadowRoot): PressDeps {
  return {
    trusted: (event) => event.isTrusted,
    visible: (el) => nativeCheckVisibility(el, { opacityProperty: true, visibilityProperty: true, contentVisibilityAuto: true }),
    pageHit: (x, y) => nativeElementsFromPoint(x, y),
    rootHit: (x, y) => nativeShadowElementsFromPoint(root, x, y),
    host,
  };
}

/**
 * Where the press was: the pointer's place for a pointer's click, the control's centre for a
 * keyboard's (Enter or Space make a click with `detail` 0 and no place) or for a form's submit.
 */
export function pressPoint(event: Event, control: Element): { x: number; y: number } {
  if (event instanceof MouseEvent && event.detail > 0) return { x: event.clientX, y: event.clientY };
  const box = control.getBoundingClientRect();
  return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
}

/**
 * Whether a press on `control` counts: trusted, the control visible, the control (or its inside)
 * first under the point in the layer's root, and the layer's host first under it in the page.
 * A check that throws (a browser without it) refuses.
 */
export function pressAllowed(event: Event, control: Element, deps: PressDeps): boolean {
  if (!deps.trusted(event)) return false;
  try {
    if (!deps.visible(control)) return false;
    const { x, y } = pressPoint(event, control);
    const inside = deps.rootHit(x, y)[0];
    if (inside === undefined || !control.contains(inside)) return false;
    return deps.pageHit(x, y)[0] === deps.host;
  } catch {
    return false;
  }
}

/** What the guard tells the layer about a card's press. */
export interface PressOutcome {
  /** A press in the card was refused: nothing was sent. */
  refused(card: string): void;
  /** A press in the card was taken: an earlier refusal no longer stands. */
  taken(card: string): void;
}

/** The card frame (`data-card`) around a node of the layer, and its id. */
function cardOf(el: Element): string | null {
  return el.closest("[data-card]")?.getAttribute("data-card") ?? null;
}

/**
 * Checks every press on a control of a card in `root`, in the capture phase, until `signal`
 * aborts. A refused click is cancelled and stopped before the card's handlers; so is a refused
 * submit. A submit that a checked click made (it has a `submitter`) needs only to be trusted.
 */
export function guardPresses(root: ShadowRoot, deps: () => PressDeps, outcome: PressOutcome, signal: AbortSignal): void {
  const judge = (event: Event, control: Element, check: () => boolean) => {
    const card = cardOf(control);
    if (card === null) return;
    if (check()) {
      outcome.taken(card);
      return;
    }
    event.preventDefault();
    event.stopImmediatePropagation();
    outcome.refused(card);
  };
  nativeAddEventListener(
    root,
    "click",
    (event) => {
      const target = event.composedPath()[0];
      if (!(target instanceof Element)) return;
      const control = target.closest(PRESSABLE);
      if (control === null) return;
      judge(event, control, () => pressAllowed(event, control, deps()));
    },
    { capture: true, signal },
  );
  nativeAddEventListener(
    root,
    "submit",
    (event) => {
      const form = event.composedPath()[0];
      if (!(form instanceof HTMLFormElement)) return;
      const submitter = typeof SubmitEvent !== "undefined" && event instanceof SubmitEvent ? event.submitter : null;
      if (submitter !== null) {
        judge(event, form, () => deps().trusted(event));
        return;
      }
      // Enter in a field of a form without a button: the field the person typed in is the press.
      const focused = root.activeElement;
      const control = focused !== null && form.contains(focused) ? focused : form;
      judge(event, form, () => pressAllowed(event, control, deps()));
    },
    { capture: true, signal },
  );
}
