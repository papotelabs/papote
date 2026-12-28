// @vitest-environment jsdom
// A tab's pane (Panes.tsx `TabPane`): its head names who lends it only when that is not already the
// pane's title ("Mockups Mockups"), and, narrow, a pane whose view fills takes a share of the page.

import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { PluginPane } from "../src/plugins/contributions";

vi.mock("../src/ui/plugins/RemoteView", () => ({ RemoteView: () => document.createElement("div") }));
vi.mock("../src/ui/plugins/WandButton", () => ({ WandButton: () => document.createElement("button") }));

const { TabPane } = await import("../src/ui/plugins/Panes");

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

  it("takes a share of a narrow page, with a least height, when its view fills", () => {
    const section = draw(paneOf("Wiki", "Pages")).querySelector<HTMLElement>("#tab-pane");
    expect(section?.className.split(/\s+/)).toEqual(expect.arrayContaining([
      "@max-regular:max-block-[38%]", "@max-regular:fills:block-[38%]", "@max-regular:fills:min-block-[min(16rem,50%)]",
    ]));
  });
});
