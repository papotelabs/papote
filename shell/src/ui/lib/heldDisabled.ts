// A button that becomes disabled while it has focus keeps that focus. The native `disabled` makes
// the browser drop focus to the page, which loses a keyboard or screen-reader user's place (after
// Save, say). So a focused button, once disabled, is drawn `aria-disabled="true"` instead: it keeps
// focus, reads as unavailable, and its press is ignored. When focus leaves, it takes the native
// `disabled` and drops out of the Tab order, as a button disabled from the start is.

import { createMemo, createSignal, type Accessor } from "solid-js";

/** What the helper needs of the element: its focus events and whether its window has focus. */
export interface FocusTarget {
  addEventListener(type: "focus" | "blur", listener: () => void): void;
  readonly ownerDocument: { hasFocus(): boolean };
}

export interface HeldDisabled {
  /** The native `disabled`: set only while disabled and not focused. */
  native: Accessor<boolean>;
  /** `aria-disabled`: `"true"` while disabled and kept focused, else absent. */
  aria: Accessor<"true" | undefined>;
  /** Whether a press is ignored now: whenever it is disabled, focused or not. */
  blocked: Accessor<boolean>;
  /** Follows `el`'s focus; call it from the element's `ref`. */
  track(el: FocusTarget): void;
}

export function createHeldDisabled(disabled: () => boolean): HeldDisabled {
  const [focused, setFocused] = createSignal(false);
  // Read through a memo made here, in the button's owner: `blocked` is read in the click handler,
  // where a prop written as a condition (`disabled={a() || b()}`) would otherwise make its own
  // memo with no owner at each press (Solid: "computations created outside a `createRoot`").
  const isDisabled = createMemo(() => disabled());
  const held = () => isDisabled() && focused();
  return {
    native: () => isDisabled() && !focused(),
    aria: () => (held() ? "true" : undefined),
    blocked: isDisabled,
    track(el) {
      el.addEventListener("focus", () => setFocused(true));
      // A blur because the window lost focus (another app in front) keeps the element the page's
      // focused one: it stays held, or the native `disabled` would move the focus off it meanwhile.
      el.addEventListener("blur", () => {
        if (el.ownerDocument.hasFocus()) setFocused(false);
      });
    },
  };
}
