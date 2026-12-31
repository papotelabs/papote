// @vitest-environment jsdom
// Values drawn through the function child of a non-keyed `<Show>`: the child runs once, untracked,
// so a plain value it returns would stay as first read while the condition stays truthy. Each of
// these changes the value while the component stays mounted: the spinner's label, the outside
// agent's notice line, and a PDF page drawn again at a new width.

import type { OutsideSession } from "@bindings/OutsideSession";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { RunLines } from "../src/ui/dock/ProviderNotes";
import { Spinner } from "../src/ui/lib/layout";
import type { PdfDocument, PdfRender } from "../src/ui/plugins/pdfEngine";
import { PdfPages, WIDTH_SETTLE_MS } from "../src/ui/plugins/PdfPages";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

function mount(view: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(view as () => Element, host);
  return host;
}

describe("a spinner", () => {
  it("says its label as it is now", () => {
    const [label, setLabel] = createSignal("Detecting…");
    const host = mount(() => createComponent(Spinner, { get label() { return label(); } }));
    setLabel("Saving…");
    expect(host.textContent).toBe("Saving…");
  });
});

describe("the outside agent's notice line", () => {
  it("follows the running turn's notice while one is shown", () => {
    const session = (notice: string): OutsideSession => ({ provider: "claude-code", sessionId: "s", model: null, synced: null, plan: null, planMicros: 0, planCostMicros: 0, notice });
    const [conversation, setConversation] = createSignal({ provider: "claude-code", outsideSession: session("Claude Code is retrying: overloaded") });
    const host = mount(() => createComponent(RunLines, { get conversation() { return conversation(); } }));
    setConversation({ provider: "claude-code", outsideSession: session("Paid extra usage is in use") });
    expect(host.querySelector('[data-run="notice"]')?.textContent).toBe("Paid extra usage is in use");
  });
});

describe("a PDF page", () => {
  it("shows the canvas drawn at the new width, not the first one", async () => {
    vi.useFakeTimers();
    let resized: ((entries: { contentRect: { width: number } }[]) => void) | undefined;
    vi.stubGlobal("ResizeObserver", class {
      constructor(cb: typeof resized) { resized = cb; }
      observe(): void { /* driven by the test */ }
      disconnect(): void { /* none */ }
    });
    vi.stubGlobal("IntersectionObserver", class {
      constructor(private readonly cb: (entries: { target: Element; isIntersecting: boolean }[]) => void) {}
      observe(el: Element): void { this.cb([{ target: el, isIntersecting: true }]); }
      unobserve(): void { /* none */ }
      disconnect(): void { /* none */ }
    });
    const drawn: HTMLCanvasElement[] = [];
    const doc: PdfDocument = {
      pages: 1,
      first: { width: 3, height: 4 },
      render: (): PdfRender => {
        const canvas = document.createElement("canvas");
        drawn.push(canvas);
        return { done: Promise.resolve({ canvas, size: { width: 3, height: 4 } }), cancel: () => undefined };
      },
      destroy: () => undefined,
    };
    const host = mount(() => createComponent(PdfPages, { doc, label: "Report" }));
    const shown = () => host.querySelector("[data-page] canvas");
    resized?.([{ contentRect: { width: 300 } }]);
    await vi.waitFor(() => { expect(shown()).toBe(drawn[0]); });
    resized?.([{ contentRect: { width: 500 } }]);
    vi.advanceTimersByTime(WIDTH_SETTLE_MS);
    await vi.waitFor(() => { expect(drawn).toHaveLength(2); });
    await vi.waitFor(() => { expect(shown()).toBe(drawn[1]); });
  });
});
