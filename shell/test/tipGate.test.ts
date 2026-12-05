// A tooltip hides while its anchor's popover or menu is open, and comes back only once the
// pointer re-enters after it closed (ui/lib/tipGate.ts, used by ui/lib/Dialog.tsx's Tooltip).

import { describe, expect, it } from "vitest";
import { TipGate } from "../src/ui/lib/tipGate";

function gate() {
  let open = false;
  const g = new TipGate(() => open);
  return {
    g,
    open: () => { open = true; g.opened(); },
    close: () => { open = false; },
  };
}

describe("TipGate", () => {
  it("lets a tooltip show while nothing is open", () => {
    const { g } = gate();
    expect(g.mayShow()).toBe(true);
    g.pointerEntered();
    expect(g.mayShow()).toBe(true);
  });

  it("holds it while the popover is open, the pointer over the anchor or not", () => {
    const { g, open } = gate();
    open();
    expect(g.mayShow()).toBe(false);
    g.pointerEntered();
    g.focusLeft();
    expect(g.mayShow()).toBe(false);
  });

  it("holds it after closing, focus coming back to the anchor included", () => {
    const { g, open, close } = gate();
    open();
    close();
    expect(g.mayShow()).toBe(false);
  });

  it("lets it show again once the pointer re-enters after closing", () => {
    const { g, open, close } = gate();
    open();
    close();
    g.pointerEntered();
    expect(g.mayShow()).toBe(true);
  });

  it("lets keyboard focus show it again once focus has left the closed anchor", () => {
    const { g, open, close } = gate();
    open();
    close();
    g.focusLeft();
    expect(g.mayShow()).toBe(true);
  });

  it("holds it when it finds the panel open before being told", () => {
    let open = false;
    const g = new TipGate(() => open);
    open = true;
    expect(g.mayShow()).toBe(false);
    open = false;
    expect(g.mayShow()).toBe(false);
  });
});
