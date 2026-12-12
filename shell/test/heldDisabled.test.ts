// A button disabled while focused keeps its focus (src/ui/lib/heldDisabled.ts): drawn
// `aria-disabled` rather than the native `disabled` (which would drop focus to the page) until
// focus leaves, its press ignored all the while. The shell's tests have no DOM, so the element is
// a stand-in that fires focus and blur as a browser would.

import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import { createHeldDisabled, type FocusTarget } from "../src/ui/lib/heldDisabled";

/** An element whose focus the test moves, in a window that has focus unless told otherwise. */
function fakeButton() {
  const listeners: Record<"focus" | "blur", (() => void)[]> = { focus: [], blur: [] };
  let windowFocused = true;
  const fire = (type: "focus" | "blur") => { for (const fn of listeners[type]) fn(); };
  const el: FocusTarget = {
    addEventListener: (type, fn) => { listeners[type].push(fn); },
    ownerDocument: { hasFocus: () => windowFocused },
  };
  return {
    el,
    focus: () => { fire("focus"); },
    blur: () => { fire("blur"); },
    windowAway: () => { windowFocused = false; fire("blur"); },
  };
}

/** A button as Button.tsx draws one: native `disabled`, `aria-disabled`, and a press that counts. */
function setup(startDisabled: boolean) {
  return createRoot((dispose) => {
    const [disabled, setDisabled] = createSignal(startDisabled);
    const hold = createHeldDisabled(disabled);
    const fake = fakeButton();
    hold.track(fake.el);
    let presses = 0;
    const press = () => { if (!hold.blocked()) presses += 1; };
    return { hold, fake, setDisabled, press, presses: () => presses, dispose };
  });
}

describe("createHeldDisabled", () => {
  it("keeps a focused button focusable when it becomes disabled, and ignores its press", () => {
    const b = setup(false);
    b.fake.focus();
    b.press();
    expect(b.presses()).toBe(1);

    b.setDisabled(true);
    // No native `disabled`, so the browser keeps the focus on it.
    expect(b.hold.native()).toBe(false);
    expect(b.hold.aria()).toBe("true");
    b.press();
    expect(b.presses()).toBe(1);
    b.dispose();
  });

  it("takes the native disabled once focus leaves, and is pressable again when enabled", () => {
    const b = setup(false);
    b.fake.focus();
    b.setDisabled(true);
    b.fake.blur();
    expect(b.hold.native()).toBe(true);
    expect(b.hold.aria()).toBeUndefined();

    b.setDisabled(false);
    expect(b.hold.native()).toBe(false);
    expect(b.hold.aria()).toBeUndefined();
    b.press();
    expect(b.presses()).toBe(1);
    b.dispose();
  });

  it("is natively disabled, out of the Tab order, when disabled without focus", () => {
    const b = setup(true);
    expect(b.hold.native()).toBe(true);
    expect(b.hold.aria()).toBeUndefined();
    b.press();
    expect(b.presses()).toBe(0);
    b.dispose();
  });

  it("stays held while another window is in front, so coming back finds it focused", () => {
    const b = setup(false);
    b.fake.focus();
    b.setDisabled(true);
    b.fake.windowAway();
    expect(b.hold.native()).toBe(false);
    expect(b.hold.aria()).toBe("true");
    b.dispose();
  });

  it("draws nothing extra while enabled", () => {
    const b = setup(false);
    b.fake.focus();
    expect(b.hold.native()).toBe(false);
    expect(b.hold.aria()).toBeUndefined();
    b.dispose();
  });
});
