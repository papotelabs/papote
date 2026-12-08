// @vitest-environment jsdom
// The terminal widget drawn (src/terminal/TerminalWidget.tsx): it attaches once xterm has opened
// and its box gives a size, though that size comes after xterm opened, and a failed load of xterm
// is tried again. xterm is a stand-in (jsdom has no layout): its screen element is `cols × rows`
// cells of the size the test sets, and only the elements a ResizeObserver watches are told of a
// change, as in a browser.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createFakeWire, type FakeWire } from "../src/terminal/fakeWire";
import { TerminalWidget } from "../src/terminal/TerminalWidget";

/** The stand-in for xtermLoad.ts, and its cell's size (0: not measured yet). */
const xterm = vi.hoisted(() => {
  const state = { cell: { width: 0, height: 0 }, module };
  function module() {
    const none = { dispose: () => undefined };
    class FakeTerminal {
      cols = 80;
      rows = 24;
      textarea: HTMLTextAreaElement | undefined;
      modes = { mouseTrackingMode: "none" };
      buffer = { active: {} };
      options: Record<string, unknown>;
      constructor(options: Record<string, unknown>) { this.options = { ...options }; }
      open(parent: HTMLElement) {
        const el = document.createElement("div");
        el.className = "xterm";
        const screen = document.createElement("div");
        screen.className = "xterm-screen";
        screen.getBoundingClientRect = () => new DOMRect(0, 0, this.cols * state.cell.width, this.rows * state.cell.height);
        this.textarea = document.createElement("textarea");
        el.append(screen, this.textarea);
        parent.append(el);
      }
      loadAddon() { /* none */ }
      registerLinkProvider() { return none; }
      attachCustomKeyEventHandler() { /* none */ }
      onData() { return none; }
      onBinary() { return none; }
      resize(cols: number, rows: number) { this.cols = cols; this.rows = rows; }
      write(_data: unknown, parsed?: () => void) { parsed?.(); }
      focus() { /* none */ }
      dispose() { /* none */ }
    }
    class Addon {
      onContextLoss() { return none; }
      dispose() { /* none */ }
    }
    return {
      createTerminal: (options: Record<string, unknown>) => new FakeTerminal(options),
      Terminal: FakeTerminal,
      WebglAddon: Addon,
      SearchAddon: Addon,
      addonSearcher: () => ({ step: () => undefined, clear: () => undefined, onResults: () => () => undefined }),
    };
  }
  return state;
});

// vi.mock is hoisted above the constant: it names the path itself.
vi.mock("../src/terminal/xtermLoad", () => xterm.module());
const XTERM_LOAD = "../src/terminal/xtermLoad";

/** ResizeObservers as a browser runs them: `resized(el)` tells only the observers watching `el`. */
const observers = new Set<{ fn: ResizeObserverCallback; watched: Set<Element> }>();
function resized(el: Element) {
  for (const o of observers) if (o.watched.has(el)) o.fn([], {} as ResizeObserver);
}

let dispose: (() => void) | undefined;

beforeEach(() => {
  xterm.cell = { width: 0, height: 0 };
  observers.clear();
  vi.stubGlobal("ResizeObserver", class {
    private o: { fn: ResizeObserverCallback; watched: Set<Element> };
    constructor(fn: ResizeObserverCallback) { this.o = { fn, watched: new Set() }; observers.add(this.o); }
    observe(el: Element) { this.o.watched.add(el); }
    unobserve(el: Element) { this.o.watched.delete(el); }
    disconnect() { this.o.watched.clear(); observers.delete(this.o); }
  });
  // jsdom lays nothing out: the box is 800 × 400 with no padding.
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(800);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(400);
  const computed = window.getComputedStyle.bind(window);
  vi.stubGlobal("getComputedStyle", (el: Element) => new Proxy(computed(el), {
    get: (style, key) => {
      if (typeof key === "string" && key.startsWith("padding")) return "0px";
      const v: unknown = Reflect.get(style, key);
      return typeof v === "function" ? (v as (...a: unknown[]) => unknown).bind(style) : v;
    },
  }));
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  vi.doMock(XTERM_LOAD, () => xterm.module());
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** A holder's widget on `wire`, drawn; answers its frame and the box xterm draws in. */
function mount(wire: FakeWire) {
  const container = document.createElement("div");
  document.body.append(container);
  dispose = render(() => createComponent(TerminalWidget, {
    wire, session: "t_1", label: "Terminal", readOnly: false, fontSize: 13, cursorStyle: "block", cursorBlink: false,
    scrollback: 1000, placeholder: "", autoFocus: false, id: "term", locale: "en", emit: () => undefined,
  }), container);
  const frame = container.querySelector<HTMLElement>("[data-terminal]");
  const host = frame?.querySelector<HTMLElement>("[data-terminal] > div > div");
  if (!frame || !host) throw new Error("the widget was not drawn");
  return { frame, host };
}

/** Lets the import, the wire's answers and Solid's effects run. */
const settle = () => new Promise<void>((done) => { setTimeout(done, 20); });

describe("the widget drawn", () => {
  it("attaches once xterm's cell gets its size after xterm opened", async () => {
    const wire = createFakeWire();
    const { frame, host } = mount(wire);
    resized(host);
    await settle();
    const screen = host.querySelector(".xterm-screen");
    expect(screen).not.toBeNull();
    // Opened, but the cell has no size yet: no box, so the attach waits.
    expect(frame.dataset.phase).toBe("idle");
    expect(wire.session.attaches).toEqual([]);
    // xterm draws its screen at the measured cell; the box around it does not change.
    xterm.cell = { width: 8, height: 16 };
    if (screen) resized(screen);
    await vi.waitFor(() => { expect(frame.dataset.phase).toBe("live"); }, { timeout: 5000 });
    expect(wire.session.attaches).toEqual([{ session: "t_1", cols: Math.floor((800 - 14) / 8), rows: Math.floor(400 / 16), mode: "hold" }]);
  });

  it("loads xterm again after a failed load", async () => {
    const errors = vi.spyOn(console, "error").mockImplementation(() => undefined);
    xterm.cell = { width: 8, height: 16 };
    // The widget's next import of xtermLoad fails, as a chunk the server no longer has.
    vi.doMock(XTERM_LOAD, () => { throw new Error("Failed to fetch dynamically imported module"); });
    vi.resetModules();
    const wire = createFakeWire();
    const { frame, host } = mount(wire);
    resized(host);
    await settle();
    expect(host.querySelector(".xterm")).toBeNull();
    expect(frame.dataset.phase).toBe("idle");
    expect(errors).toHaveBeenCalled();
    // It says so, with the reason and Try again, rather than "No terminal session".
    const note = frame.querySelector("[data-terminal-note='load-failed']");
    expect(note?.textContent).toContain("The terminal could not be loaded");
    expect(note?.querySelectorAll("p")).toHaveLength(2);
    expect(frame.querySelector("[data-terminal-note='idle']")).toBeNull();
    vi.doMock(XTERM_LOAD, () => xterm.module());
    vi.resetModules();
    note?.querySelector("button")?.click();
    // Re-importing the widget's modules takes longer under coverage: wait on the state, not a delay.
    await vi.waitFor(() => { expect(frame.dataset.phase).toBe("live"); }, { timeout: 5000 });
    expect(host.querySelector(".xterm")).not.toBeNull();
    expect(wire.session.attaches).toHaveLength(1);
  });
});
