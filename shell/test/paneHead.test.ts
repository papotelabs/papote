// @vitest-environment jsdom
// A tab's pane (Panes.tsx `TabPane`): its head names who lends it only when that is not already the
// pane's title ("Mockups Mockups"), and, narrow, a pane whose view fills takes half the page.

import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { PluginPane } from "../src/plugins/contributions";

vi.mock("../src/ui/plugins/RemoteView", () => ({ RemoteView: () => document.createElement("div") }));
vi.mock("../src/ui/plugins/WandButton", () => ({ WandButton: () => document.createElement("button") }));

const { PANE_TURNS_BELOW, TabPane } = await import("../src/ui/plugins/Panes");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

function paneOf(name: string, title: string): PluginPane {
  const pane = { id: "list", title, bar: "tab:p" as const, view: "views/list.js" };
  const plugin = {
    id: "p", name, version: "0.1.0", description: "", added: { plugin: "p" } as unknown as PluginGrant, state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [pane],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {},
  } as PluginView;
  return { plugin, pane, key: "p:list" };
}

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function draw(entry: PluginPane): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(TabPane, { workspace: "w", snapshot: undefined, entry, route: { tab: "p", path: [], query: {} } }), host);
  return host;
}

describe("a tab pane's head", () => {
  it("names the plugin that lends it beside a title of its own", () => {
    const host = draw(paneOf("Wiki", "Pages"));
    expect(host.querySelector("h2")?.textContent).toBe("Pages");
    expect(host.querySelector("[data-pane-lender]")?.textContent).toBe("Wiki");
  });

  it("does not name it twice when the pane is named after it", () => {
    const host = draw(paneOf("Mockups", "Mockups"));
    expect(host.querySelector("h2")?.textContent).toBe("Mockups");
    expect(host.querySelector("[data-pane-lender]")).toBeNull();
  });

  // QA: stacked above a narrow page, the pane left the diff a strip of 57px. Narrow, it fills the
  // work area in its turn, and no longer has a height of its own to drag.
  it("fills a narrow work area in its turn, with no share of height nor height splitter", () => {
    const section = draw(paneOf("Wiki", "Pages")).querySelector<HTMLElement>("#tab-pane");
    const classes = section?.className.split(/\s+/) ?? [];
    expect(classes).toEqual(expect.arrayContaining(["@max-[40rem]/page:inline-auto", "@max-[40rem]/page:flex-1"]));
    expect(classes.some((c) => c.includes("tab-pane-h") || c.includes("max-block-"))).toBe(false);
    expect(section?.hasAttribute("data-turn-away")).toBe(false);
  });

  // QA: at 1280×800 with the conversations panel open the page is about 46rem, under the compact
  // class's 48rem: both still stand side by side there. They take turns only under 40rem.
  it("stands beside the page down to a page of 40rem, not the compact class", () => {
    const section = draw(paneOf("Wiki", "Pages")).querySelector<HTMLElement>("#tab-pane");
    const classes = section?.className.split(/\s+/) ?? [];
    expect(PANE_TURNS_BELOW).toBe("40rem");
    expect(classes.some((c) => c.startsWith("@max-regular"))).toBe(false);
    expect(classes).toContain(`@max-[${PANE_TURNS_BELOW}]/page:inline-auto`);
    const bars = [...(section?.querySelectorAll<HTMLElement>('[role="separator"]') ?? [])];
    expect(bars.map((b) => [b.dataset.action, b.getAttribute("aria-orientation")])).toEqual([["resize-tab-pane", "vertical"]]);
    expect(bars[0]?.className).toContain(`@max-[${PANE_TURNS_BELOW}]/page:hidden`);
  });
});
