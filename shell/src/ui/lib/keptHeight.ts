// A box the person resizes by its grip (a text area's `resize-y`), whose height is kept under its
// owner's `keep` name (useKept.ts): read when the press that dragged it ends (the browser writes
// the dragged height in the element's style), put back when it is drawn again or shows another item.

import { createEffect, on, untrack, type Accessor } from "solid-js";
import { useKept } from "./useKept";

/** The tallest height kept, in px. */
const MAX_HEIGHT = 10_000;

/** A kept height: a positive whole number of px, at most MAX_HEIGHT. */
export const readHeight = (value: unknown): number | undefined =>
  (typeof value === "number" && Number.isInteger(value) && value > 0 && value <= MAX_HEIGHT ? value : undefined);

/** Keeps the dragged height of the element given to the answered `ref` under `keep`. With no name nothing is stored. */
export function useKeptHeight(keep: Accessor<string | undefined>): (el: HTMLElement) => void {
  const [height, setHeight] = useKept<number | null>(keep, "height", null, readHeight);
  let box: HTMLElement | undefined;
  // Whether a kept height was put on the box, so another item with none takes it off again.
  let placed = false;
  createEffect(on(keep, () => {
    const h = untrack(height);
    if (box === undefined || (h === null && !placed)) return;
    box.style.height = h === null ? "" : `${String(h)}px`;
    placed = h !== null;
  }));
  return (el) => {
    box = el;
    el.addEventListener("pointerup", () => {
      const h = Math.round(Number.parseFloat(el.style.height));
      if (readHeight(h) !== undefined && h !== untrack(height)) setHeight(h);
    });
  };
}
