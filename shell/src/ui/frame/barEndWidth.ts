// The width of the top bar's end (topbarLook.ts's BAR_END: the header items, the robot, the bell,
// the gear), kept as `--bar-end-w` on the bar, for the start's cap (BAR_START): the start may take
// everything the bar leaves once the search is its icon and the end has its buttons, which vary
// with the plugins' header items, so they are measured rather than guessed. Under regular width
// the end has no box (`contents`) and nothing is set.

import { createSignal, onCleanup } from "solid-js";

export function createEndWidth(): { ref: (el: HTMLElement) => void; style: () => Record<string, string> | undefined } {
  const [width, setWidth] = createSignal<number | null>(null);
  const ref = (el: HTMLElement) => {
    if (typeof ResizeObserver !== "function") return;
    const measure = () => {
      const w = el.getBoundingClientRect().width;
      setWidth(w > 0 ? Math.ceil(w) : null);
    };
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    measure();
    onCleanup(() => { observer.disconnect(); });
  };
  return {
    ref,
    style: () => {
      const w = width();
      return w === null ? undefined : { "--bar-end-w": `${String(w)}px` };
    },
  };
}
