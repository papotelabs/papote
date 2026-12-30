// @vitest-environment jsdom
// A page header led by its tabs (`lead: "tabs"`: ui/lib/nav/PageHeader.tsx, MetaRoom.tsx,
// pageHeaderLook.ts's PAGE_HEADER_TABS): what the prop becomes, when its meta gives way, and the
// header drawn by the bridge: its title a hidden heading that still names it, its strip, meta,
// spacer and actions in their places, an action's text that may fold, and the title form as before.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { leadOf, metaFits } from "../src/ui/lib/nav/pageHeaderModel";
import { FakeWorker } from "./fakes";

const worker = new FakeWorker();

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  viewDeps: (): RuntimeDeps => ({
    load: () => Promise.resolve("// view"),
    spawn: () => worker,
    call: () => Promise.resolve(null),
    setTimer: () => 1,
    clearTimer: () => undefined,
    later: () => undefined,
  }),
  listenToViewEvents: () => () => undefined,
  reloadsOf: () => 0,
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: undefined }),
  forgetViews: () => undefined,
}));

const { RemoteView } = await import("../src/ui/plugins/RemoteView");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; worker.posted = []; });

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

type Wire = { id: string; kind: "element"; tag: string; props: Record<string, unknown>; events: string[]; children: Wire[] };
const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: Wire[] = [], events: string[] = []): Wire => ({ id, kind: "element", tag, props, events, children });

async function mount(node: Wire): Promise<HTMLElement> {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "w", plugin: "p", pluginName: "P", path: "views/tab.js", viewId: "tab", slot: "shell.tab", context: {},
  }), host);
  await flush();
  worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node }] });
  await flush();
  return host;
}

const need = <T extends Element>(found: T | null, what: string): T => {
  if (!found) throw new Error(`no ${what}`);
  return found;
};

/** The Dashboard's header: its dashboards as tabs, a primary Add panel, the rest in ⋯. */
const dashboard = (props: Record<string, unknown> = { lead: "tabs" }) =>
  el("h", "ui-page-header", { title: "Dashboard", icon: "layout-dashboard", meta: "10 panels", ...props }, [
    el("tb", "ui-page-toolbar", {
      label: "Dashboard actions",
      overflowLabel: "Actions for Home",
      items: [
        { key: "add-panel", label: "Add panel", icon: "plus", tone: "primary" },
        { key: "plain", label: "Plain" },
        { key: "delete", label: "Delete", icon: "trash-2", show: "menu" },
      ],
    }, [
      el("ts", "ui-tabs", { label: "Dashboards", addLabel: "New dashboard", reorderable: true }, [
        el("a", "ui-tab", { key: "a", label: "Home", icon: "layout-dashboard", current: true }),
        el("b", "ui-tab", { key: "b", label: "Status", icon: "activity" }),
      ], ["select", "add", "reorder"]),
    ], ["press"]),
  ]);

describe("what a header's lead reads", () => {
  it("is tabs only when asked, else the title", () => {
    expect(leadOf("tabs")).toBe("tabs");
    expect(leadOf("title")).toBe("title");
    expect(leadOf("TABS")).toBe("title");
    expect(leadOf(undefined)).toBe("title");
    expect(leadOf(1)).toBe("title");
  });
});

describe("metaFits", () => {
  it("gives way while the tabs scroll, whatever the room", () => {
    expect(metaFits(true, true, 500, 60, 8)).toBe(false);
    expect(metaFits(false, true, 500, 60, 8)).toBe(false);
  });
  it("stays while the tabs fit, and comes back only once the free room holds it and a gap", () => {
    expect(metaFits(true, false, 0, 60, 8)).toBe(true);
    expect(metaFits(false, false, 68, 60, 8)).toBe(true);
    expect(metaFits(false, false, 67, 60, 8)).toBe(false);
  });
});

describe("a header led by its tabs", () => {
  it("keeps its title as the hidden heading that names it, with no title row nor probe", async () => {
    const host = await mount(dashboard());
    const header = need(host.querySelector<HTMLElement>("header.ui-page-header"), "header");
    expect(header.dataset.lead).toBe("tabs");
    expect(header.classList.contains("@container/ph")).toBe(true);
    const h2 = need(header.querySelector("h2"), "heading");
    expect(header.getAttribute("aria-labelledby")).toBe(h2.id);
    expect(h2.textContent).toBe("Dashboard");
    expect(h2.closest(".ui-page-header-title")?.classList.contains("sr-only")).toBe(true);
    // The title's probe is the header's own child; the toolbar's probe is not that one.
    expect(header.querySelector(":scope > .invisible.fixed")).toBeNull();
    expect(header.style.getPropertyValue("--title-w")).toBe("");
  });

  it("draws the strip as the header's, then the spacer, the meta and the actions, in that order", async () => {
    const host = await mount(dashboard());
    const bar = need(host.querySelector<HTMLElement>("[data-node=tb]"), "toolbar");
    expect(bar.classList.contains("[&_.ui-tab[data-current]]:shadow-[inset_0_-2px_0_var(--accent)]")).toBe(true);
    expect(bar.classList.contains("[&_.ui-tabs]:border")).toBe(false);
    const controls = need(bar.querySelector<HTMLElement>(".ui-page-toolbar-controls"), "controls");
    expect(controls.classList.contains("order-1")).toBe(true);
    expect(controls.classList.contains("flex-nowrap")).toBe(true);
    expect(controls.querySelector("[role=tablist]")?.getAttribute("aria-label")).toBe("Dashboards");
    expect(controls.querySelector("[data-action=add-tab]")?.getAttribute("aria-label")).toBe("New dashboard");
    expect(need(host.querySelector(".ui-page-header-spacer"), "spacer").classList.contains("order-2")).toBe(true);
    const meta = need(host.querySelector(".ui-page-meta"), "meta");
    expect(meta.textContent).toBe("10 panels");
    expect(meta.classList.contains("order-3")).toBe(true);
    expect(meta.classList.contains("basis-full")).toBe(false);
    expect(need(host.querySelector(".ui-page-toolbar-actions"), "actions").classList.contains("order-4")).toBe(true);
    expect(need(host.querySelector(".ui-page-header-end"), "end").classList.contains("order-5")).toBe(true);
  });

  it("wraps the text of an action with an icon so it can fold, its name and a tooltip kept", async () => {
    const host = await mount(dashboard());
    const add = need(host.querySelector<HTMLButtonElement>(".ui-page-toolbar-actions [data-live] [data-key=add-panel]"), "Add panel");
    expect(add.dataset.tone).toBe("primary");
    expect(add.querySelector(".ui-toolbar-label")?.textContent).toBe("Add panel");
    expect(add.title).toBe("Add panel");
    // No icon to stand for it: its text stays, unwrapped.
    const plain = need(host.querySelector<HTMLButtonElement>("[data-live] [data-key=plain]"), "Plain");
    expect(plain.querySelector(".ui-toolbar-label")).toBeNull();
    expect(plain.textContent).toBe("Plain");
  });

  it("hides its meta while the tabs scroll, and draws it again once the row has room", async () => {
    const host = await mount(dashboard());
    const meta = need(host.querySelector<HTMLElement>(".ui-page-meta"), "meta");
    const spacer = need(host.querySelector<HTMLElement>(".ui-page-header-spacer"), "spacer");
    const list = need(host.querySelector<HTMLElement>(".ui-tabs-list"), "tab list");
    let room = 0;
    let scroll = 500;
    spacer.getBoundingClientRect = () => ({ width: room }) as DOMRect;
    meta.getBoundingClientRect = () => ({ width: 60 }) as DOMRect;
    Object.defineProperty(list, "clientWidth", { configurable: true, get: () => 200 });
    Object.defineProperty(list, "scrollWidth", { configurable: true, get: () => scroll });
    list.setAttribute("data-more", "end");
    await vi.waitFor(() => { expect(meta.classList.contains("invisible")).toBe(true); });
    expect(meta.classList.contains("absolute")).toBe(true);
    // The tabs fit, but the row cannot hold the meta yet: it stays away.
    scroll = 200;
    room = 40;
    list.removeAttribute("data-more");
    await flush();
    expect(meta.classList.contains("invisible")).toBe(true);
    room = 120;
    list.setAttribute("data-more", "");
    await vi.waitFor(() => { expect(meta.classList.contains("invisible")).toBe(false); });
  });

  it("goes back to the title form when the lead is taken off, its meta drawn", async () => {
    const host = await mount(dashboard());
    const meta = need(host.querySelector<HTMLElement>(".ui-page-meta"), "meta");
    const list = need(host.querySelector<HTMLElement>(".ui-tabs-list"), "tab list");
    Object.defineProperty(list, "scrollWidth", { configurable: true, get: () => 500 });
    list.setAttribute("data-more", "end");
    await vi.waitFor(() => { expect(meta.classList.contains("invisible")).toBe(true); });
    worker.emit({ t: "mutations", records: [{ op: "prop", id: "h", name: "lead", value: null }] });
    await vi.waitFor(() => { expect(host.querySelector("header")?.dataset.lead).toBeUndefined(); });
    expect(host.querySelector(".ui-page-header-spacer")).toBeNull();
    const back = need(host.querySelector<HTMLElement>(".ui-page-meta"), "meta");
    expect(back.classList.contains("basis-full")).toBe(true);
    expect(back.classList.contains("invisible")).toBe(false);
  });
});

describe("a header led by its title, as before", () => {
  it("draws no spacer, no hidden heading, its strip boxed and its actions' text whole", async () => {
    const host = await mount(dashboard({}));
    const header = need(host.querySelector<HTMLElement>("header.ui-page-header"), "header");
    expect(header.dataset.lead).toBeUndefined();
    expect(header.classList.contains("border-be")).toBe(true);
    expect(header.querySelector(".ui-page-header-title")?.classList.contains("sr-only")).toBe(false);
    expect(host.querySelector(".ui-page-header-spacer")).toBeNull();
    expect(host.querySelector(".ui-toolbar-label")).toBeNull();
    expect(need(host.querySelector<HTMLElement>("[data-node=tb]"), "toolbar").classList.contains("[&_.ui-tabs]:border")).toBe(true);
    const add = need(host.querySelector<HTMLButtonElement>("[data-live] [data-key=add-panel]"), "Add panel");
    expect(add.textContent).toBe("Add panel");
    expect(add.hasAttribute("title")).toBe(false);
  });
});
