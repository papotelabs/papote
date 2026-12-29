// @vitest-environment jsdom
// A top-bar view item keeps its room while it loads: its width once drawn is kept per machine
// (validated on read, saved only when it changed), and reserved on its box while pending only.

import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("../src/ui/plugins/RemoteView", () => ({ RemoteView: (props: { pending?: JSX.Element }) => props.pending }));

import { BAR_ITEM_MAX_PX, LAYOUT_KEY, barItemWidth, keepBarItemWidth, parseLayout } from "../src/state/layout";
import { BAR_RESERVE, barReserveStyle, keepDrawnWidth } from "../src/ui/plugins/barReserve";
import { PluginStatusItems } from "../src/ui/plugins/StatusItems";

type Callback = (entries: { borderBoxSize: { inlineSize: number }[]; contentRect: { width: number } }[]) => void;
let observed: { callback: Callback; disconnected: boolean }[] = [];
let dispose: (() => void) | undefined;

beforeEach(() => {
  observed = [];
  vi.stubGlobal("ResizeObserver", class {
    private readonly entry: { callback: Callback; disconnected: boolean };
    constructor(callback: Callback) { this.entry = { callback, disconnected: false }; observed.push(this.entry); }
    observe(): void { /* told by the test */ }
    disconnect(): void { this.entry.disconnected = true; }
  });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const resize = (width: number) => { observed.at(-1)?.callback([{ borderBoxSize: [{ inlineSize: width }], contentRect: { width } }]); };
const kept = (): unknown => (JSON.parse(localStorage.getItem(LAYOUT_KEY) ?? "{}") as { barItems?: unknown }).barItems;

describe("a top-bar item's kept width", () => {
  it("reads only finite widths from 0 to the cap, and nothing from a stored value that is no record", () => {
    expect(parseLayout({ barItems: { "git.branch": 191.6, a: -1, b: BAR_ITEM_MAX_PX + 1, c: "12", d: 0 } }).barItems).toEqual({ "git.branch": 192, d: 0 });
    expect(parseLayout({ barItems: [3] }).barItems).toEqual({});
    expect(parseLayout(undefined).barItems).toEqual({});
  });

  it("is saved when it changed only, capped, and a width that is no number is ignored", () => {
    const write = vi.spyOn(Storage.prototype, "setItem");
    expect(barItemWidth("x.chip")).toBeNull();
    expect(barReserveStyle("x.chip")).toEqual({});
    keepBarItemWidth("x.chip", 120.4);
    keepBarItemWidth("x.chip", 120);
    keepBarItemWidth("x.chip", Number.NaN);
    expect(write).toHaveBeenCalledTimes(1);
    expect(barItemWidth("x.chip")).toBe(120);
    keepBarItemWidth("x.chip", 9000);
    expect(barItemWidth("x.chip")).toBe(BAR_ITEM_MAX_PX);
    expect(kept()).toMatchObject({ "x.chip": BAR_ITEM_MAX_PX });
  });

  it("never throws when the storage refuses", () => {
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => { throw new Error("refused"); });
    expect(() => { keepBarItemWidth("x.refused", 50); }).not.toThrow();
    expect(barItemWidth("x.refused")).toBe(50);
  });
});

describe("measuring a top-bar item", () => {
  function box(state: string, shown = true): HTMLElement {
    const el = document.createElement("span");
    el.innerHTML = `<div class="remote-view" data-view-state="${state}"></div>`;
    document.body.append(el);
    vi.spyOn(el, "getClientRects").mockReturnValue((shown ? [new DOMRect()] : []) as unknown as DOMRectList);
    return el;
  }

  it("keeps the width of a drawn view, never of one loading or of a hidden bar, and stops", () => {
    const loading = box("loading");
    keepDrawnWidth(loading, "m.loading");
    resize(40);
    expect(barItemWidth("m.loading")).toBeNull();
    const hidden = box("drawn", false);
    keepDrawnWidth(hidden, "m.hidden");
    resize(0);
    expect(barItemWidth("m.hidden")).toBeNull();
    const drawn = box("drawn");
    const stop = keepDrawnWidth(drawn, "m.drawn");
    resize(192);
    expect(barItemWidth("m.drawn")).toBe(192);
    stop();
    expect(observed.at(-1)?.disconnected).toBe(true);
  });

  it("keeps nothing from a phone-wide window, whose view draws smaller", () => {
    vi.stubGlobal("matchMedia", (query: string) => ({ matches: !query.includes("min-width") }));
    keepDrawnWidth(box("drawn"), "m.phone");
    resize(100);
    expect(barItemWidth("m.phone")).toBeNull();
  });

  it("does nothing where there is no ResizeObserver", () => {
    vi.stubGlobal("ResizeObserver", undefined);
    expect(() => { keepDrawnWidth(box("drawn"), "m.none")(); }).not.toThrow();
  });
});

describe("a status item drawn by a view", () => {
  function plugin(area: string | undefined): PluginView {
    return {
      id: "git", name: "Git", version: "0.1.0", description: "", added: null, state: "running", keepAlive: false, error: null,
      keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], cards: [], panes: [],
      status: [{ id: "branch", title: "Branch", side: "right", area, view: "views/branch.js" } as unknown as PluginView["status"][number]],
      commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {},
    };
  }
  function item(place: "header" | "right"): HTMLElement {
    const snapshot: PluginsSnapshot = { plugins: { git: plugin(place === "header" ? "header" : undefined) } };
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(PluginStatusItems, { workspace: "dev", snapshot, place }), host);
    return host.querySelector<HTMLElement>('[data-status="git.branch"]') as HTMLElement;
  }

  it("in the top bar, reserves its kept width while its view is pending", () => {
    keepBarItemWidth("git.branch", 192);
    const status = item("header");
    expect(status.style.getPropertyValue("--bar-reserve")).toBe("192px");
    expect(status.className).toContain(BAR_RESERVE);
    expect(status.querySelector("[data-bar-pending]")?.textContent).toBe("Branch");
    expect(observed).toHaveLength(1);
  });

  it("in the top bar, follows the last width measured without being mounted again", () => {
    keepBarItemWidth("git.branch", 192);
    const status = item("header");
    keepBarItemWidth("git.branch", 210);
    expect(status.style.getPropertyValue("--bar-reserve")).toBe("210px");
    expect(document.querySelector('[data-status="git.branch"]')).toBe(status);
  });

  it("in the status bar, reserves nothing and measures nothing", () => {
    keepBarItemWidth("git.branch", 192);
    const status = item("right");
    expect(status.style.getPropertyValue("--bar-reserve")).toBe("");
    expect(status.className).not.toContain(BAR_RESERVE);
    expect(observed).toHaveLength(0);
  });
});
