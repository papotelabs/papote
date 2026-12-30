// @vitest-environment jsdom
// The panel's splitter stands inside the pane it resizes (ui/frame/PanelChrome.tsx), so it is in a
// landmark (axe's region rule), and still measures the shell's grid around it (Layout.tsx's
// FrameShell, `data-frame-shell`) to bound the width ← and → give. So does a tab pane's
// (ui/plugins/Panes.tsx TabPane): last in the pane's own section, it measures the row the pane
// sits in, not the pane.

import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

vi.mock("../src/ui/plugins/RemoteView", () => ({ RemoteView: () => document.createElement("div") }));
vi.mock("../src/ui/plugins/WandButton", () => ({ WandButton: () => document.createElement("button") }));

const { dockWidth, paneWidth, setDockWidth, setPaneWidth } = await import("../src/state/layout");
const { Splitter } = await import("../src/ui/frame/PanelChrome");
const { TabPane } = await import("../src/ui/plugins/Panes");

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; setDockWidth(null); setPaneWidth(null); });

describe("the panel's splitter", () => {
  it("is in the pane's landmark and resizes against the shell's grid", async () => {
    const shell = document.createElement("div");
    shell.dataset.frameShell = "";
    shell.style.gridTemplateColumns = "800px 0px 400px 48px";
    Object.defineProperty(shell, "clientWidth", { value: 1248 });
    const pane = document.createElement("aside");
    pane.setAttribute("aria-label", "Conversations");
    shell.append(pane);
    document.body.append(shell);
    dispose = render(() => createComponent(Splitter, {}), pane);
    const bar = pane.querySelector<HTMLElement>('[role="separator"]');
    expect(bar?.closest("aside")).toBe(pane);
    await vi.waitFor(() => { expect(bar?.getAttribute("aria-valuenow")).toBe("400"); });
    bar?.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }));
    expect(dockWidth()).toBe(416);
  });
});

describe("a tab pane's splitter", () => {
  it("is in the pane's own landmark and bounds the width by the row around the pane", () => {
    const pane = { id: "list", title: "Pages", bar: "tab:p" as const, view: "views/list.js" };
    const plugin = {
      id: "p", name: "Wiki", version: "0.1.0", description: "", added: { plugin: "p" } as unknown as PluginGrant, state: "running", keepAlive: false, error: null,
      keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [pane],
      commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {},
    } as PluginView;
    const row = document.createElement("div");
    Object.defineProperty(row, "clientWidth", { value: 1000 });
    document.body.append(row);
    dispose = render(() => createComponent(TabPane, { workspace: "w", snapshot: undefined, entry: { plugin, pane, key: "p:list" }, route: { tab: "p", path: [], query: {} } }), row);
    const bar = row.querySelector<HTMLElement>('[data-action="resize-tab-pane"]');
    expect(bar?.parentElement?.id).toBe("tab-pane");
    expect(bar?.closest("section")?.getAttribute("aria-label")).toBe("Pages");
    // The row's 1000 px less the rail and the page's least room (23 rem): 632 at most.
    expect(bar?.getAttribute("aria-valuemax")).toBe("632");
    bar?.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true }));
    expect(paneWidth()).toBe(632);
  });
});
