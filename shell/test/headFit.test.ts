// @vitest-environment jsdom
// The status line's fit (state/headFit.ts, ui/dock/headFit.tsx): which parts leave as the row
// narrows, in the mockups' order, and the measure that brings them back only when the row holds
// them whole.

import { createComponent, createRoot, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { FIT_MOST, fitLevel, leastLevel, shownAt, type FitPart } from "../src/state/headFit";
import { HeadFitProvider, createHeadFit, overflows, useHeadFit } from "../src/ui/dock/headFit";

afterEach(() => { document.body.innerHTML = ""; vi.unstubAllGlobals(); });

describe("the parts a width allows", () => {
  it("lets each come back from its width: cost 28rem, branch 34, effort and the word 40, approval and tags 48", () => {
    expect(leastLevel(20)).toBe(5);
    expect(leastLevel(27.9)).toBe(5);
    expect(leastLevel(28)).toBe(4);
    expect(leastLevel(34)).toBe(3);
    expect(leastLevel(40)).toBe(2);
    expect(leastLevel(48)).toBe(0);
    expect(leastLevel(75)).toBe(0);
  });

  it("draws everything in a row not laid out yet", () => {
    expect(leastLevel(0)).toBe(0);
    expect(leastLevel(Number.NaN)).toBe(0);
  });

  it("lets parts go in the mockups' order: tags, approval, effort and the word, branch, cost, model, the agent's name", () => {
    const order: FitPart[] = ["tags", "approval", "effort", "branch", "cost", "model", "agent"];
    order.forEach((part, i) => {
      expect(shownAt(part, i)).toBe(true);
      expect(shownAt(part, i + 1)).toBe(false);
    });
    expect(shownAt("context", 2)).toBe(true);
    expect(shownAt("context", 3)).toBe(false);
  });

  it("steps up from the width's level while the row does not hold its parts, and stops at the last", () => {
    const tried: number[] = [];
    expect(fitLevel(25, (l) => { tried.push(l); return l < 6; })).toBe(6);
    expect(tried).toEqual([5, 6]);
    expect(fitLevel(60, () => false)).toBe(0);
    expect(fitLevel(20, () => true)).toBe(FIT_MOST);
  });
});

/** An element whose box and content widths the test sets. */
function sized(el: HTMLElement, client: number, scroll: number): HTMLElement {
  Object.defineProperty(el, "clientWidth", { configurable: true, get: () => client });
  Object.defineProperty(el, "scrollWidth", { configurable: true, get: () => scroll });
  return el;
}

describe("whether a row holds its parts", () => {
  it("does not when it is wider than its box, or a marked text is cut", () => {
    const row = sized(document.createElement("div"), 300, 300);
    expect(overflows(row)).toBe(false);
    const name = sized(document.createElement("span"), 40, 60);
    row.append(name);
    expect(overflows(row)).toBe(false);
    name.setAttribute("data-fit-cut", "");
    expect(overflows(row)).toBe(true);
    expect(overflows(sized(document.createElement("div"), 300, 320))).toBe(true);
  });
});

describe("the measure", () => {
  it("draws the level that fits the head's width, and measures again on a resize", async () => {
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => { frames.push(cb); return frames.length; });
    vi.stubGlobal("cancelAnimationFrame", () => undefined);
    let resized: (() => void) | undefined;
    vi.stubGlobal("ResizeObserver", class { constructor(cb: () => void) { resized = cb; } observe() { /* the test resizes */ } disconnect() { /* none */ } });
    let headWidth = 400;
    const head = document.createElement("div");
    Object.defineProperty(head, "clientWidth", { configurable: true, get: () => headWidth });
    const row = document.createElement("div");
    // The row holds its parts from level 6 at 400 px, at any level at 800 px.
    let level = () => 0;
    Object.defineProperty(row, "clientWidth", { configurable: true, get: () => 100 });
    Object.defineProperty(row, "scrollWidth", { configurable: true, get: () => (headWidth >= 800 || level() >= 6 ? 100 : 140) });
    document.body.append(head, row);
    const fit = createRoot(() => createHeadFit(() => head, () => row));
    level = fit.level;
    const run = () => { frames.splice(0).forEach((f) => { f(0); }); };
    await vi.waitFor(() => { expect(frames.length).toBeGreaterThan(0); });
    run();
    expect(fit.level()).toBe(6);
    expect(fit.shows("agent")).toBe(true);
    expect(fit.shows("model")).toBe(false);
    headWidth = 800;
    resized?.();
    run();
    expect(fit.level()).toBe(0);
    expect(fit.shows("tags")).toBe(true);
  });
});

describe("the parts outside a status line", () => {
  it("are all drawn; inside one, as its fit says", () => {
    const Probe = () => {
      const fit = useHeadFit();
      return String(fit("model"));
    };
    const host = document.createElement("div");
    document.body.append(host);
    const [shown] = createSignal(false);
    const dispose = render(() => [
      createComponent(Probe, {}),
      createComponent(HeadFitProvider, { value: () => shown(), get children() { return createComponent(Probe, {}); } }),
    ], host);
    expect(host.textContent).toBe("truefalse");
    dispose();
  });
});
