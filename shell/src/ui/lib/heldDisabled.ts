// A button that becomes disabled while it has focus keeps that focus. The native `disabled` makes
// the browser drop focus to the page, which loses a keyboard or screen-reader user's place (after
// Save, say). So a focused button, once disabled, is drawn `aria-disabled="true"` instead: it keeps
// focus, reads as unavailable, and its press is ignored. When focus leaves, it takes the native
// `disabled` and drops out of the Tab order, as a button disabled from the start is.

import { createSignal, type Accessor } from "solid-js";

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
  const held = () => disabled() && focused();
  return {
    native: () => disabled() && !focused(),
    aria: () => (held() ? "true" : undefined),
    blocked: disabled,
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
