// @vitest-environment jsdom
// The tabs' moves keep one mover per list (state/tabStripKeys.ts): the top-bar strip and the rail
// may both lend, and a focused tab is moved by the mover whose list holds it, whichever gives back.

import { afterEach, describe, expect, it, vi } from "vitest";
import { lendTabMove, moveFocusedTab } from "../src/state/tabStripKeys";

afterEach(() => { document.body.innerHTML = ""; });

function list(key: string): HTMLElement {
  const el = document.createElement("div");
  el.dataset.keyScope = "tab-strip";
  const tab = document.createElement("a");
  tab.dataset.key = key;
  tab.tabIndex = 0;
  el.append(tab);
  document.body.append(el);
  return el;
}
const focusTab = (el: HTMLElement) => { (el.querySelector("[data-key]") as HTMLElement).focus(); };

describe("lendTabMove with two lists", () => {
  it("still moves a tab of the first list after the second list's mover is given back", () => {
    const one = list("a");
    const two = list("b");
    const a = vi.fn();
    const b = vi.fn();
    const giveA = lendTabMove(a, () => one);
    const giveB = lendTabMove(b, () => two);
    giveB();
    focusTab(one);
    moveFocusedTab(1);
    expect(a).toHaveBeenCalledWith("a", 1);
    expect(b).not.toHaveBeenCalled();
    giveA();
  });

  it("calls the mover whose list holds the focused tab, and only it", () => {
    const one = list("a");
    const two = list("b");
    const a = vi.fn();
    const b = vi.fn();
    const giveA = lendTabMove(a, () => one);
    const giveB = lendTabMove(b, () => two);
    focusTab(two);
    moveFocusedTab(-1);
    expect(b.mock.calls).toEqual([["b", -1]]);
    expect(a).not.toHaveBeenCalled();
    focusTab(one);
    moveFocusedTab(1);
    expect(a.mock.calls).toEqual([["a", 1]]);
    expect(b).toHaveBeenCalledTimes(1);
    giveA();
    giveB();
  });

  it("calls nothing once both are given back", () => {
    const one = list("a");
    const two = list("b");
    const a = vi.fn();
    const b = vi.fn();
    lendTabMove(a, () => one)();
    lendTabMove(b, () => two)();
    focusTab(one);
    moveFocusedTab(1);
    focusTab(two);
    moveFocusedTab(1);
    expect(a).not.toHaveBeenCalled();
    expect(b).not.toHaveBeenCalled();
  });
});
