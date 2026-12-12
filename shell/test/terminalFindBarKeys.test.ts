// @vitest-environment jsdom
// The terminal's find bar keys (wiki: Terminal widget, "Find"): Enter in the query field steps to
// a match; Enter on a toggle or a button is that button's own (not prevented, no step), so Close
// closes and Previous goes back.

import { createComponent, createRoot } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import { createTerminalFind, type TerminalFind } from "../src/terminal/find";
import { TerminalFindBar } from "../src/terminal/TerminalFindBar";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

function mount() {
  const steps: boolean[] = [];
  let disposeFind: () => void = () => undefined;
  const real = createRoot((d) => { disposeFind = d; return createTerminalFind({ emit: () => undefined, say: () => undefined }); });
  const find: TerminalFind = { ...real, go: (forward) => { steps.push(forward); } };
  const root = document.createElement("div");
  document.body.append(root);
  const stop = render(() => createComponent(TerminalFindBar, { find, queryRef: () => undefined, onClose: () => undefined }), root);
  dispose = () => { stop(); disposeFind(); };
  const at = (sel: string) => {
    const el = root.querySelector(sel);
    if (!el) throw new Error(`no ${sel}`);
    return el;
  };
  return { steps, at };
}

const enter = (el: Element, shiftKey = false) => {
  const e = new KeyboardEvent("keydown", { key: "Enter", shiftKey, bubbles: true, cancelable: true });
  el.dispatchEvent(e);
  return e;
};

describe("the terminal's find bar keys", () => {
  it("steps on Enter and Shift Enter in the query field", () => {
    const { steps, at } = mount();
    expect(enter(at("[data-terminal-find-query]")).defaultPrevented).toBe(true);
    enter(at("[data-terminal-find-query]"), true);
    expect(steps).toEqual([true, false]);
  });

  it("leaves Enter on a toggle or a button to that button", () => {
    const { steps, at } = mount();
    for (const sel of ["[data-terminal-find-option='regexp']", "[data-terminal-find-close]"]) {
      expect(enter(at(sel)).defaultPrevented).toBe(false);
    }
    expect(steps).toEqual([]);
  });
});
