// Measures a row for the navigation family: the room it has (`available`) and the width each of
// its entries would take if all were drawn (`widths`, read from a hidden copy, the probe, that
// draws them all). A ResizeObserver feeds both, so a label that changes or a window that
// narrows is measured again. Where there is no ResizeObserver (a test) it measures once.

import { createSignal, onCleanup, type Accessor } from "solid-js";

export interface FitMeasure {
  /** The inline size the bar has, in px; Infinity before it is measured. */
  available: Accessor<number>;
  /** The inline size of each child of the probe, in px; empty before it is measured. */
  widths: Accessor<number[]>;
  /** `ref` of the element whose width is the room. */
  bar: (el: HTMLElement) => void;
  /** `ref` of the hidden element drawing every entry. */
  probe: (el: HTMLElement) => void;
  /** Measure again now: call it after the entries changed. */
  measure: () => void;
}

/** A measure for one row; call it in a component, so its observers stop with it. */
export function createFitMeasure(): FitMeasure {
  const [available, setAvailable] = createSignal(Number.POSITIVE_INFINITY);
  const [widths, setWidths] = createSignal<number[]>([]);
  let barEl: HTMLElement | undefined;
  let probeEl: HTMLElement | undefined;
  const same = (a: readonly number[], b: readonly number[]) => a.length === b.length && a.every((n, i) => n === b[i]);
  const measure = () => {
    if (barEl) {
      const w = barEl.getBoundingClientRect().width;
      if (w > 0) setAvailable(w);
    }
    if (probeEl) {
      const next = Array.from(probeEl.children).map((c) => c.getBoundingClientRect().width);
      setWidths((prev) => (same(prev, next) ? prev : next));
    }
  };
  const observe = (el: HTMLElement) => {
    if (typeof ResizeObserver !== "function") return;
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    onCleanup(() => { observer.disconnect(); });
  };
  return {
    available,
    widths,
    measure,
    bar: (el) => { barEl = el; observe(el); measure(); },
    probe: (el) => { probeEl = el; observe(el); measure(); },
  };
}

/**
 * The class of a probe: drawn, so it measures, but unseen, unreachable and out of the flow. At its
 * whole natural width (`inline-max`), so a ResizeObserver on it still sees a label change; `fixed`
 * at the window's corner, so however wide it is it adds no scrollable overflow to the pane or tab
 * it sits in (an `absolute` one widened the box that scrolls: a long page title scrolled the tab).
 */
export const PROBE = "pointer-events-none invisible fixed inset-bs-0 inset-is-0 flex inline-max flex-nowrap whitespace-nowrap";
