// @vitest-environment jsdom
// The tabs rail drawn (ui/frame/TabsRail.tsx): its forms and the collapse button, kept across
// reloads; the tooltips of the icons-only form; the one Tab stop and its ↑ ↓ Home End; the tabs out
// of the list's view counted on All tabs; the Marketplace link at the foot, in each form; the
// menu's Move up and Move down; the vertical drag.
// jsdom lays nothing out: `lay` gives the list its boxes, a column of ROW_PX rows.

import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const world = vi.hoisted((): { snapshot: unknown; resized: (() => void)[] } => ({ snapshot: undefined, resized: [] }));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: world.snapshot }),
}));

import { LAYOUT_KEY, setTabsCollapsed } from "../src/state/layout";
import { navigate } from "../src/state/router";
import { closeShellMenu, menuRequest } from "../src/state/shellMenu";
import { NO_PREFS, saveTabPrefs, tabPrefs } from "../src/state/tabOrder";
import { RAIL_TIP_DELAY_MS } from "../src/ui/lib/Rail";
import { TabsRail } from "../src/ui/frame/TabsRail";
import { inView, keyTarget, moreAtY, revealY } from "../src/ui/frame/tabStrip";

function plugin(id: string, over: Partial<PluginView> = {}): PluginView {
  return {
    id, name: id, version: "0.1.0", description: "", added: null, state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [{ id, title: id, view: "v.js" }], status: [], cards: [], panes: [],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {}, ...over,
  };
}
const IDS = ["wiki", "git", "files", "dashboard", "runner", "terminal", "notes", "zed"];
const snapshot = (): PluginsSnapshot => ({
  plugins: Object.fromEntries([...IDS.map((id) => plugin(id)), plugin("lab", { experimental: true })].map((p) => [p.id, p])),
});
const ORDER = ["dashboard", "files", "git", "runner", "terminal", "wiki", "notes", "zed", "lab"];

const ROW_PX = 40;
/** Gives `list` a box `height` high and each row one of ROW_PX, placed by the list's scroll, which stops at its ends. */
function lay(list: HTMLElement, height: number): void {
  const rows = () => [...list.querySelectorAll<HTMLElement>("[data-key]")];
  const box = (top: number, h: number) => ({ top, bottom: top + h, height: h, left: 0, right: 160, width: 160, x: 0, y: top }) as DOMRect;
  let at = 0;
  Object.defineProperty(list, "scrollHeight", { configurable: true, get: () => rows().length * ROW_PX });
  Object.defineProperty(list, "clientHeight", { configurable: true, get: () => height });
  Object.defineProperty(list, "scrollTop", {
    configurable: true,
    get: () => at,
    set: (to: number) => {
      const next = Math.max(0, Math.min(rows().length * ROW_PX - height, to));
      if (next === at) return;
      at = next;
      list.dispatchEvent(new Event("scroll"));
    },
  });
  list.getBoundingClientRect = () => box(0, height);
  for (const row of rows()) row.getBoundingClientRect = () => box(rows().indexOf(row) * ROW_PX - at, ROW_PX);
  // The row under a point, as the drag reads it.
  document.elementFromPoint = (_x: number, y: number) => rows()[Math.floor((y + at) / ROW_PX)] ?? null;
}

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class {
    constructor(private readonly changed: () => void) {}
    observe(): void { world.resized.push(this.changed); }
    disconnect(): void { /* none */ }
  });
  HTMLElement.prototype.setPointerCapture = () => undefined;
  // jsdom has no CSS.escape, and keeps `:focus-visible` from a programmatic focus: here a focus is the keyboard's.
  if (typeof (globalThis as { CSS?: { escape?: unknown } }).CSS?.escape !== "function") vi.stubGlobal("CSS", { escape: (s: string) => s.replace(/["\\]/g, "\\$&") });
  // eslint-disable-next-line @typescript-eslint/unbound-method -- called below with the element as `this`
  const matches = Element.prototype.matches;
  Object.defineProperty(Element.prototype, "matches", {
    configurable: true,
    value: function matchesFocusVisible(this: Element, selector: string): boolean {
      return selector === ":focus-visible" ? document.activeElement === this : matches.call(this, selector);
    },
  });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  world.resized.length = 0;
  saveTabPrefs("dev", NO_PREFS);
  setTabsCollapsed(false);
  closeShellMenu();
  navigate("/");
  vi.useRealTimers();
});

function mount(address: string, height = 600) {
  world.snapshot = snapshot();
  navigate(address);
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(TabsRail, { slug: "dev" }), host);
  const rail = host.querySelector<HTMLElement>('[data-part="tabs-rail"]') as HTMLElement;
  const list = host.querySelector<HTMLElement>('[data-part="tab-list"]') as HTMLElement;
  lay(list, height);
  for (const changed of world.resized) changed();
  const tab = (segment: string) => list.querySelector<HTMLAnchorElement>(`[data-tab="${segment}"]`) as HTMLAnchorElement;
  const all = host.querySelector<HTMLButtonElement>("#all-tabs") as HTMLButtonElement;
  const toggle = host.querySelector<HTMLButtonElement>('[data-action="toggle-tabs-rail"]') as HTMLButtonElement;
  const market = host.querySelector<HTMLAnchorElement>('[data-action="open-marketplace"]') as HTMLAnchorElement;
  const tip = () => host.querySelector<HTMLElement>('[data-part="rail-tip"]');
  return { host, rail, list, tab, all, toggle, market, tip };
}
const key = (target: EventTarget, init: KeyboardEventInit) => {
  const e = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init });
  target.dispatchEvent(e);
  return e;
};
const order = (list: HTMLElement) => [...list.querySelectorAll<HTMLElement>("[data-tab]")].map((t) => t.dataset.tab);
const stops = (list: HTMLElement) => [...list.querySelectorAll<HTMLElement>('[tabindex="0"]')].map((t) => t.dataset.tab);

describe("the tabs rail", () => {
  it("lists the tabs in order down the rail, the open one filled and the list's one Tab stop", () => {
    const r = mount("/w/dev/git");
    expect(r.rail.tagName).toBe("NAV");
    expect(r.rail.dataset.slot).toBe("shell.tab");
    expect(r.rail.dataset.form).toBe("labels");
    expect(order(r.list)).toEqual(ORDER);
    expect(r.tab("git").getAttribute("aria-current")).toBe("page");
    expect(r.list.querySelectorAll("[aria-current]")).toHaveLength(1);
    expect(stops(r.list)).toEqual(["git"]);
    expect(r.tab("lab").querySelector("[data-experimental]")?.getAttribute("aria-label")).toBeTruthy();
    // A label that may be cut says itself whole in the title.
    expect(r.tab("git").title).toBe("git");
  });

  it("collapses to its icons and back, by a real button that says which, the choice kept", () => {
    const r = mount("/w/dev/git");
    expect(r.toggle.getAttribute("aria-label")).toBe("Collapse sidebar");
    expect(r.toggle.getAttribute("aria-expanded")).toBe("true");
    expect(r.toggle.getAttribute("aria-controls")).toBe(r.list.id);
    r.toggle.click();
    expect(r.rail.dataset.form).toBe("icons");
    expect(r.toggle.getAttribute("aria-label")).toBe("Expand sidebar");
    expect(r.toggle.getAttribute("aria-expanded")).toBe("false");
    expect(JSON.parse(localStorage.getItem(LAYOUT_KEY) ?? "{}")).toMatchObject({ tabsCollapsed: true });
    // Every tab keeps its name for assistive software; the tooltip says it on screen, not the title.
    expect(r.tab("files").textContent).toContain("files");
    expect(r.tab("files").hasAttribute("title")).toBe(false);
    r.toggle.click();
    expect(r.rail.dataset.form).toBe("labels");
    expect(JSON.parse(localStorage.getItem(LAYOUT_KEY) ?? "{}")).toMatchObject({ tabsCollapsed: false });
  });

  it("shows a collapsed tab's name beside it after a pause under the pointer, and not once expanded", () => {
    vi.useFakeTimers();
    const r = mount("/w/dev/git");
    r.toggle.click();
    r.tab("files").dispatchEvent(new MouseEvent("pointerenter"));
    expect(r.tip()).toBeNull();
    vi.advanceTimersByTime(RAIL_TIP_DELAY_MS);
    expect(r.tip()?.textContent).toBe("files");
    expect(r.tip()?.dataset.tipFor).toBe("files");
    expect(r.tip()?.getAttribute("aria-hidden")).toBe("true");
    r.tab("files").dispatchEvent(new MouseEvent("pointerleave"));
    expect(r.tip()).toBeNull();
    // A press hides it, and it does not come back until the pointer has left.
    r.tab("files").dispatchEvent(new MouseEvent("pointerenter"));
    r.tab("files").dispatchEvent(new MouseEvent("pointerdown", { bubbles: true }));
    r.tab("files").dispatchEvent(new MouseEvent("pointerenter"));
    vi.advanceTimersByTime(RAIL_TIP_DELAY_MS);
    expect(r.tip()).toBeNull();
    r.tab("files").dispatchEvent(new MouseEvent("pointerleave"));
    // Expanded, the label is on screen: no tooltip for a tab; the collapse button keeps its own.
    r.toggle.click();
    r.tab("files").dispatchEvent(new MouseEvent("pointerenter"));
    vi.advanceTimersByTime(RAIL_TIP_DELAY_MS);
    expect(r.tip()).toBeNull();
    r.toggle.dispatchEvent(new MouseEvent("pointerenter"));
    vi.advanceTimersByTime(RAIL_TIP_DELAY_MS);
    expect(r.tip()?.textContent).toBe("Collapse sidebar");
  });

  it("shows a collapsed tab's name at once on keyboard focus, gone on Escape and on blur", () => {
    const r = mount("/w/dev/git");
    r.toggle.click();
    r.tab("git").focus();
    expect(r.tip()?.textContent).toBe("git");
    key(r.tab("git"), { key: "ArrowDown" });
    expect(document.activeElement).toBe(r.tab("runner"));
    expect(r.tip()?.textContent).toBe("runner");
    key(r.tab("runner"), { key: "Escape" });
    expect(r.tip()).toBeNull();
    r.tab("runner").blur();
    r.tab("runner").focus();
    expect(r.tip()?.textContent).toBe("runner");
    r.tab("runner").blur();
    expect(r.tip()).toBeNull();
  });

  it("leads to the Marketplace by a link first in the foot, before All tabs, named in each form", () => {
    const at = "/settings/plugins/marketplace?ws=dev";
    const check = (r: ReturnType<typeof mount>, form: string) => {
      expect(r.rail.dataset.form).toBe(form);
      expect(r.market.tagName).toBe("A");
      expect(r.market.getAttribute("href")).toBe(at);
      expect(r.market.textContent).toBe("Marketplace");
      expect(r.market.querySelector("svg")).not.toBeNull();
      expect(r.market.parentElement?.dataset.part).toBe("rail-foot");
      expect(r.market.parentElement?.firstElementChild).toBe(r.market);
      // In the page's order: Marketplace, then All tabs.
      expect([...r.host.querySelectorAll('[data-action="open-marketplace"], #all-tabs')]).toEqual([r.market, r.all]);
      // Not a tab of the list: no Tab stop of its own to steal, no drag, no menu.
      expect(r.list.contains(r.market)).toBe(false);
    };
    const wide = mount("/w/dev/git");
    check(wide, "labels");
    expect(wide.market.title).toBe("Marketplace");
    wide.toggle.click();
    check(wide, "icons");
    // The tooltip says the name on screen: no title.
    expect(wide.market.hasAttribute("title")).toBe(false);
    wide.toggle.click();
    dispose?.();
    document.body.innerHTML = "";
    // A window under 90rem: the icon over the label.
    vi.stubGlobal("matchMedia", (query: string) => ({ matches: true, media: query, addEventListener: () => undefined, removeEventListener: () => undefined }));
    try {
      check(mount("/w/dev/git"), "stacked");
    } finally {
      vi.stubGlobal("matchMedia", undefined);
    }
  });

  it("names the Marketplace in the tooltip while icons alone, and opens it on a click", () => {
    vi.useFakeTimers();
    const r = mount("/w/dev/git");
    r.market.dispatchEvent(new MouseEvent("pointerenter"));
    vi.advanceTimersByTime(RAIL_TIP_DELAY_MS);
    expect(r.tip()).toBeNull();
    r.market.dispatchEvent(new MouseEvent("pointerleave"));
    r.toggle.click();
    r.market.dispatchEvent(new MouseEvent("pointerenter"));
    vi.advanceTimersByTime(RAIL_TIP_DELAY_MS);
    expect(r.tip()?.textContent).toBe("Marketplace");
    expect(r.tip()?.dataset.tipFor).toBe("marketplace");
    r.market.dispatchEvent(new MouseEvent("pointerleave"));
    r.market.focus();
    expect(r.tip()?.textContent).toBe("Marketplace");
    r.market.blur();
    expect(location.pathname).toBe("/w/dev/git");
    r.market.click();
    expect(`${location.pathname}${location.search}`).toBe("/settings/plugins/marketplace?ws=dev");
  });

  it("moves the focus with ↑ ↓ Home End, around the ends; ← and → are not its keys", () => {
    const r = mount("/w/dev/dashboard");
    r.tab("dashboard").focus();
    expect(key(r.tab("dashboard"), { key: "ArrowDown" }).defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(r.tab("files"));
    key(r.tab("files"), { key: "End" });
    expect(document.activeElement).toBe(r.tab("lab"));
    key(r.tab("lab"), { key: "ArrowDown" });
    expect(document.activeElement).toBe(r.tab("dashboard"));
    key(r.tab("dashboard"), { key: "ArrowUp" });
    expect(document.activeElement).toBe(r.tab("lab"));
    key(r.tab("lab"), { key: "Home" });
    expect(document.activeElement).toBe(r.tab("dashboard"));
    expect(key(r.tab("dashboard"), { key: "ArrowRight" }).defaultPrevented).toBe(false);
    expect(stops(r.list)).toEqual(["dashboard"]);
  });

  it("counts the tabs out of the list's view on All tabs, and fades the sides that hold more", () => {
    // 9 rows of 40px in 200px: the rows whose middle is under 200 are out of view.
    const r = mount("/w/dev/git", 200);
    expect(r.list.dataset.more).toBe("end");
    expect(r.all.getAttribute("aria-label")).toBe("All tabs: 4 more out of view");
    expect(r.all.querySelector('[data-part="all-tabs-more"]')?.textContent).toBe("+4");
    // Two rows above, two below.
    r.list.scrollTop = 80;
    expect(r.list.dataset.more).toBe("both");
    expect(r.all.querySelector('[data-part="all-tabs-more"]')?.textContent).toBe("+4");
    // The open tab scrolled away: All tabs stands for it rather than count.
    r.list.scrollTop = 160;
    expect(r.list.dataset.more).toBe("start");
    expect(r.all.getAttribute("aria-current")).toBe("page");
    expect(r.all.querySelector('[data-part="all-tabs-more"]')).toBeNull();
    expect(r.all.getAttribute("aria-label")).toBe("All tabs: git is open, scrolled out of view");
    r.list.scrollTop = 0;
    // Room for every tab: no count.
    lay(r.list, 600);
    for (const changed of world.resized) changed();
    expect(r.all.querySelector('[data-part="all-tabs-more"]')).toBeNull();
    expect(r.all.getAttribute("aria-label")).toBe("All tabs");
  });

  it("brings the open tab into view down the list when the address moves", () => {
    const r = mount("/w/dev/dashboard", 200);
    navigate("/w/dev/lab");
    expect(inView(r.list, r.tab("lab"), "y")).toBe(true);
    expect(r.list.dataset.more).toBe("start");
  });

  it("offers Move up and Move down in a tab's menu, then its plugins' items", () => {
    const r = mount("/w/dev/git");
    r.tab("dashboard").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 10, clientY: 10 }));
    const asked = menuRequest();
    expect(asked?.place).toBe("tab:dashboard/title");
    const items = asked?.shellItems ?? [];
    expect(items.map((i) => [i.id, i.label, i.disabled === true])).toEqual([
      ["tab-move-up", "Move up", true],
      ["tab-move-down", "Move down", false],
      ["tab-hide", "Hide tab", false],
    ]);
    items[1]?.run();
    expect(order(r.list).slice(0, 2)).toEqual(["files", "dashboard"]);
  });

  it("moves a tab by a vertical drag, onto the half of the row it is dropped on", () => {
    const r = mount("/w/dev/git");
    const press = (type: string, y: number) => new MouseEvent(type, { bubbles: true, button: 0, clientX: 20, clientY: y });
    // Files (the second row) dropped on the lower half of Runner (the fourth).
    r.tab("files").dispatchEvent(press("pointerdown", 60));
    r.list.dispatchEvent(press("pointermove", 100));
    r.list.dispatchEvent(press("pointermove", 150));
    r.list.dispatchEvent(press("pointerup", 150));
    expect(order(r.list).slice(0, 4)).toEqual(["dashboard", "git", "runner", "files"]);
    expect(tabPrefs("dev").order.slice(0, 4)).toEqual(["dashboard", "git", "runner", "files"]);
  });
});

describe("a column's scroll", () => {
  const column = (height: number) => {
    const el = document.createElement("div");
    for (let i = 0; i < 10; i += 1) {
      const row = document.createElement("a");
      row.href = "#";
      row.dataset.key = `t${String(i)}`;
      el.append(row);
    }
    document.body.append(el);
    lay(el, height);
    return el;
  };
  const row = (el: HTMLElement, i: number) => el.querySelectorAll<HTMLElement>("[data-key]")[i] as HTMLElement;

  it("says which ends hold more rows", () => {
    const el = column(200);
    expect(moreAtY(el)).toBe("end");
    el.scrollTop = 100;
    expect(moreAtY(el)).toBe("both");
    el.scrollTop = 9999;
    expect(moreAtY(el)).toBe("start");
    lay(el, 800);
    expect(moreAtY(el)).toBeNull();
  });

  it("brings a row whole into view, clear of the fades, by the column's scroll alone", () => {
    const el = column(200);
    expect(inView(el, row(el, 6), "y")).toBe(false);
    revealY(el, row(el, 6));
    expect(inView(el, row(el, 6), "y")).toBe(true);
    const after = el.scrollTop;
    revealY(el, row(el, 6));
    expect(el.scrollTop).toBe(after);
    revealY(el, row(el, 0));
    expect(el.scrollTop).toBe(0);
  });

  it("finds the row ↑ ↓ Home End move the focus to; a modifier is a move of the tab", () => {
    const el = column(200);
    const to = (from: number, init: KeyboardEventInit) => {
      row(el, from).focus();
      return keyTarget(el, new KeyboardEvent("keydown", init), "y")?.dataset.key ?? null;
    };
    expect(to(0, { key: "ArrowDown" })).toBe("t1");
    expect(to(0, { key: "ArrowUp" })).toBe("t9");
    expect(to(4, { key: "End" })).toBe("t9");
    expect(to(4, { key: "ArrowRight" })).toBeNull();
    expect(to(4, { key: "ArrowDown", altKey: true, shiftKey: true })).toBeNull();
  });
});
