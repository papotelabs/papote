// Whether Papote's window is in front: the window's focus and blur, the document's visibility,
// and, while the focus is in a frame of the page (the window then hears nothing), the page asked
// every second and at once by `check`.

import { describe, expect, it } from "vitest";
import { FRONT_CHECK_MS, createAppFront, type FrontDeps } from "../src/state/appFront";

function page(visible: boolean, focused: boolean) {
  const now = { visible, focused };
  const heard = new Map<string, () => void>();
  const watch: { tick: (() => void) | null; ms: number } = { tick: null, ms: 0 };
  const deps: FrontDeps = {
    visible: () => now.visible,
    focused: () => now.focused,
    listen: (event, fn) => { heard.set(event, fn); },
    every: (fn, ms) => {
      watch.tick = fn;
      watch.ms = ms;
      return () => { watch.tick = null; };
    },
  };
  const app = createAppFront(deps);
  app.follow();
  return { now, app, watch, fire: (event: "focus" | "blur" | "visibilitychange") => { heard.get(event)?.(); } };
}

describe("createAppFront", () => {
  it("follows the window's blur and focus, and the document's visibility", () => {
    const p = page(true, true);
    expect([p.app.visible(), p.app.front()]).toEqual([true, true]);
    expect(p.watch.tick).toBeNull();
    p.now.focused = false;
    p.fire("blur");
    expect([p.app.visible(), p.app.front()]).toEqual([true, false]);
    p.now.visible = false;
    p.fire("visibilitychange");
    expect([p.app.visible(), p.app.front()]).toEqual([false, false]);
    p.now.visible = true;
    p.now.focused = true;
    p.fire("visibilitychange");
    p.fire("focus");
    expect([p.app.visible(), p.app.front()]).toEqual([true, true]);
  });

  it("hears the person leave and come back while the focus is in a frame", () => {
    const p = page(true, true);
    // The focus goes into a frame: the window's blur, the page still focused.
    p.fire("blur");
    expect(p.app.front()).toBe(true);
    expect(p.watch.ms).toBe(FRONT_CHECK_MS);
    // Another program takes the focus: no event reaches the window.
    p.now.focused = false;
    expect(p.app.front()).toBe(true);
    p.watch.tick?.();
    expect(p.app.front()).toBe(false);
    // Back into the frame: no event either.
    p.now.focused = true;
    p.watch.tick?.();
    expect(p.app.front()).toBe(true);
    // The focus back in the page itself: the window's events tell again.
    p.fire("focus");
    expect(p.watch.tick).toBeNull();
    expect(p.app.front()).toBe(true);
  });

  it("check asks at once, between two ticks", () => {
    const p = page(true, true);
    p.fire("blur");
    p.now.focused = false;
    expect(p.app.check()).toBe(false);
    expect(p.app.front()).toBe(false);
  });

  it("asks from the start when opened behind another window", () => {
    const p = page(true, false);
    expect(p.app.front()).toBe(false);
    expect(p.watch.tick).not.toBeNull();
    // The first press lands in a frame: no focus event for the window.
    p.now.focused = true;
    p.watch.tick?.();
    expect(p.app.front()).toBe(true);
  });
});
