// @vitest-environment jsdom
// The workspace's tabs on its Settings pages: the rail beside the page from regular width
// (ui/frame/WorkspaceView.tsx, TabsRail.tsx) and the strip under the top bar below it (Topbar.tsx,
// HeaderTabs.tsx), on every page (the Marketplace and an install page too), with no tab marked
// open, the list still one Tab stop, and each tab leading back to where it was left with the
// open conversation. The frame's other parts are stubs.

import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const h = vi.hoisted(() => {
  const listeners = new Set<() => void>();
  let width = 80;
  const plugins: unknown = null;
  return {
    plugins,
    workspace: { slug: "dev", name: "Dev", folder: null, avatar: null, settings: {} },
    setWidth: (w: number) => { width = w; for (const l of listeners) l(); },
    matchMedia: (query: string) => {
      const under = Number(/width < ([\d.]+)rem/.exec(query)?.[1] ?? "0");
      return {
        get matches() { return width < under; },
        addEventListener: (_: string, l: () => void) => { listeners.add(l); },
        removeEventListener: (_: string, l: () => void) => { listeners.delete(l); },
      };
    },
  };
});

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  workspaces: { status: "ready", error: null, list: [h.workspace] },
  useWorkspace: () => () => ({ status: "ready", error: null, errorCode: null, data: { workspace: h.workspace, conversations: {} } }),
}));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: h.plugins }),
}));
vi.mock("../src/ui/frame/PanelChrome", () => ({ ConversationsRail: () => null, PhoneTabbar: () => null, Splitter: () => null, collapseRight: () => undefined }));
vi.mock("../src/ui/frame/Layout", () => ({
  CONVERSATIONS_PANE: "",
  FrameShell: (p: { children: JSX.Element }) => p.children,
  PageColumn: (p: { children: JSX.Element }) => p.children,
}));
vi.mock("../src/ui/dock/Dock", () => ({ Dock: () => null, ConversationList: () => null }));
vi.mock("../src/ui/frame/WorkArea", () => ({ WorkArea: () => null }));
vi.mock("../src/ui/frame/StatusBar", () => ({ StatusBar: () => null }));
vi.mock("../src/ui/frame/Agents", () => ({ Agents: () => null }));
vi.mock("../src/ui/frame/Bell", () => ({ Bell: () => null }));
vi.mock("../src/ui/plugins/InjectPlace", () => ({ InjectPlace: () => null }));
vi.mock("../src/ui/plugins/Replaceable", () => ({ Replaceable: (p: { children: JSX.Element }) => p.children }));

const { navigate } = await import("../src/state/router");
const { NO_PREFS, saveTabPrefs } = await import("../src/state/tabOrder");
const { rememberTabPlace } = await import("../src/state/tabPlaces");
const { WorkspaceView } = await import("../src/ui/frame/WorkspaceView");
const { Topbar } = await import("../src/ui/frame/Topbar");

function plugin(id: string): PluginView {
  return {
    id, name: id, version: "0.1.0", description: "", added: null, state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [{ id, title: id, view: "v.js" }], status: [], cards: [], panes: [],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {},
  };
}
const snapshot = (): PluginsSnapshot => ({ plugins: Object.fromEntries(["files", "git", "wiki"].map((id) => [id, plugin(id)])) });

/** The open conversation, kept in each address. */
const C = "c_1";
/** Settings' pages the person may stand on, the Marketplace and an install page included. */
const PAGES = [`/settings/workspace/folder?ws=dev&c=${C}`, `/settings/plugins/marketplace?ws=dev&c=${C}`, `/settings/plugins/marketplace/install/file?ws=dev&c=${C}`];
const settingsPage = { label: "Settings", icon: () => null, render: () => null };

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("matchMedia", h.matchMedia);
  if (typeof (globalThis as { CSS?: { escape?: unknown } }).CSS?.escape !== "function") vi.stubGlobal("CSS", { escape: (s: string) => s });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  saveTabPrefs("dev", NO_PREFS);
  navigate("/");
});

function mount(address: string, widthRem: number, view: () => JSX.Element): HTMLElement {
  h.plugins = snapshot();
  h.setWidth(widthRem);
  navigate(address);
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(view, host);
  return host;
}
const rail = (address: string) => mount(address, 100, () => createComponent(WorkspaceView, { slug: "dev", page: settingsPage }));
// Compact width: from 44rem (narrow under it) to 48rem (styles/breakpoints.ts).
const strip = (address: string, widthRem = 46) => mount(address, widthRem, () => createComponent(Topbar, { workspace: h.workspace as never, settings: true }));

/** The tabs drawn, with what says which is open and which takes the Tab key. */
function tabsOf(host: HTMLElement) {
  const tabs = [...host.querySelectorAll<HTMLAnchorElement>("[data-tab]")];
  return {
    order: tabs.map((t) => t.dataset.tab),
    current: [...host.querySelectorAll('[data-tab][aria-current], #all-tabs[aria-current]')],
    stops: tabs.filter((t) => t.tabIndex === 0).map((t) => t.dataset.tab),
    tab: (segment: string) => tabs.find((t) => t.dataset.tab === segment) as HTMLAnchorElement,
  };
}

describe("the tabs rail on a Settings page", () => {
  it.each(PAGES)("stands beside %s, no tab open, the first one the list's Tab stop", (address) => {
    const host = rail(address);
    expect(host.querySelector('[data-part="tabs-rail"]')).not.toBeNull();
    const t = tabsOf(host);
    expect(t.order).toEqual(["files", "git", "wiki"]);
    expect(t.current).toEqual([]);
    expect(t.stops).toEqual(["files"]);
  });

  it("keeps the person's order and hidden tabs, All tabs not standing for any", () => {
    saveTabPrefs("dev", { ...NO_PREFS, order: ["wiki", "files", "git"], hidden: ["files"] });
    const host = rail(PAGES[0] ?? "");
    const t = tabsOf(host);
    expect(t.order).toEqual(["wiki", "git"]);
    expect(t.current).toEqual([]);
    expect(host.querySelector("#all-tabs")?.getAttribute("aria-label")).toBe("All tabs");
  });

  it("opens a tab where it was left, the conversation kept", () => {
    rememberTabPlace("dev", "git", ["log"], { ref: "main" });
    const t = tabsOf(rail(PAGES[0] ?? ""));
    expect(t.tab("git").getAttribute("href")).toBe(`/w/dev/git/log?c=${C}&ref=main`);
    t.tab("files").click();
    expect(`${location.pathname}${location.search}`).toBe(`/w/dev/files?c=${C}`);
  });

  it("marks the open tab again once the person is back on it", () => {
    const host = rail(PAGES[0] ?? "");
    navigate(`/w/dev/git?c=${C}`);
    expect(tabsOf(host).current.map((e) => (e as HTMLElement).dataset.tab)).toEqual(["git"]);
  });
});

describe("the tab strip under the top bar on a Settings page", () => {
  it.each(PAGES)("is drawn on %s at compact width, no tab open, one Tab stop", (address) => {
    const host = strip(address);
    expect(host.querySelector('[data-part="bar-tabs"] [data-part="tab-strip"]')).not.toBeNull();
    const t = tabsOf(host);
    expect(t.order).toEqual(["files", "git", "wiki"]);
    expect(t.current).toEqual([]);
    expect(t.stops).toEqual(["files"]);
    // The gear still says where the person is.
    expect(host.querySelector('[data-action="open-settings"]')?.getAttribute("aria-current")).toBe("page");
  });

  it("is drawn at a phone's width too, each tab keeping the conversation", () => {
    const t = tabsOf(strip(PAGES[1] ?? "", 24));
    expect(t.order).toEqual(["files", "git", "wiki"]);
    expect(t.tab("wiki").getAttribute("href")).toBe(`/w/dev/wiki?c=${C}`);
  });

  it("is not in the bar from regular width, where the rail holds the tabs", () => {
    expect(strip(PAGES[0] ?? "", 100).querySelector('[data-part="tab-strip"]')).toBeNull();
  });
});
