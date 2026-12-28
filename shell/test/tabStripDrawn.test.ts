// @vitest-environment jsdom
// The header's tab strip as a scroller (ui/frame/tabStrip.ts, HeaderTabs.tsx): the open tab kept in
// view by scrolling the strip alone, the "All tabs" button standing for it once the person scrolled
// it away, the edges that fade, the vertical wheel, the one Tab stop and its arrows; and the All
// tabs list's flask, Reset order and height. jsdom lays nothing out: `lay` gives the strip its boxes.

import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createComponent, createRoot, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const world = vi.hoisted((): { snapshot: unknown; resized: (() => void)[] } => ({ snapshot: undefined, resized: [] }));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: world.snapshot }),
}));

import { navigate } from "../src/state/router";
import { NO_PREFS, saveTabPrefs } from "../src/state/tabOrder";
import { listRoom } from "../src/ui/frame/AllTabs";
import { allTabsEntries } from "../src/ui/frame/frameMenus";
import { HeaderTabs } from "../src/ui/frame/HeaderTabs";
import { FADE_PX, createStripView, inView, keyTarget, moreAt, reveal, wheelSideways } from "../src/ui/frame/tabStrip";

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

const TAB_PX = 100;
/** Gives `strip` a box `width` wide and each tab one of TAB_PX, placed by the strip's scroll, which stops at its ends. */
function lay(strip: HTMLElement, width: number): void {
  const tabs = () => [...strip.querySelectorAll<HTMLElement>("[data-key]")];
  const box = (left: number, w: number) => ({ left, right: left + w, width: w, top: 0, bottom: 40, height: 40, x: left, y: 0 }) as DOMRect;
  // A strip laid again keeps its scroll, as far as its new size allows.
  let at = Math.max(0, Math.min(tabs().length * TAB_PX - width, strip.scrollLeft));
  Object.defineProperty(strip, "scrollWidth", { configurable: true, get: () => tabs().length * TAB_PX });
  Object.defineProperty(strip, "clientWidth", { configurable: true, get: () => width });
  Object.defineProperty(strip, "scrollLeft", {
    configurable: true,
    get: () => at,
    set: (to: number) => {
      const next = Math.max(0, Math.min(tabs().length * TAB_PX - width, to));
      if (next === at) return;
      at = next;
      strip.dispatchEvent(new Event("scroll"));
    },
  });
  strip.getBoundingClientRect = () => box(0, width);
  for (const tab of tabs()) tab.getBoundingClientRect = () => box(tabs().indexOf(tab) * TAB_PX - at, TAB_PX);
}

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class {
    constructor(private readonly changed: () => void) {}
    observe(): void { world.resized.push(this.changed); }
    disconnect(): void { /* none */ }
  });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  world.resized.length = 0;
  saveTabPrefs("dev", NO_PREFS);
  navigate("/");
});

const key = (target: EventTarget, init: KeyboardEventInit) => {
  const e = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init });
  target.dispatchEvent(e);
  return e;
};

describe("a strip's scroll", () => {
  const strip = (): HTMLElement => {
    const el = document.createElement("div");
    for (let i = 0; i < 10; i += 1) {
      const tab = document.createElement("a");
      tab.href = "#";
      tab.dataset.key = `t${String(i)}`;
      el.append(tab);
    }
    document.body.append(el);
    lay(el, 300);
    return el;
  };
  const tab = (el: HTMLElement, i: number) => el.querySelectorAll<HTMLElement>("[data-key]")[i] as HTMLElement;

  it("says which sides hold more tabs", () => {
    const el = strip();
    expect(moreAt(el)).toBe("end");
    el.scrollLeft = 200;
    expect(moreAt(el)).toBe("both");
    el.scrollLeft = 9999;
    expect(moreAt(el)).toBe("start");
    lay(el, 2000);
    expect(moreAt(el)).toBeNull();
  });

  it("brings a tab whole into view, clear of the fades, by the strip's scroll alone", () => {
    const el = strip();
    expect(inView(el, tab(el, 5))).toBe(false);
    reveal(el, tab(el, 5));
    expect(el.scrollLeft).toBe(600 - 300 + FADE_PX);
    expect(inView(el, tab(el, 5))).toBe(true);
    reveal(el, tab(el, 5));
    expect(el.scrollLeft).toBe(324);
    reveal(el, tab(el, 0));
    expect(el.scrollLeft).toBe(0);
  });

  it("turns a vertical wheel into a sideways scroll, and leaves the others to the browser", () => {
    const el = strip();
    const wheel = (init: WheelEventInit) => {
      const e = new WheelEvent("wheel", { bubbles: true, cancelable: true, ...init });
      wheelSideways(el, e);
      return e.defaultPrevented;
    };
    expect(wheel({ deltaY: 100 })).toBe(true);
    expect(el.scrollLeft).toBe(100);
    expect(wheel({ deltaY: 3, deltaMode: 1 })).toBe(true);
    expect(el.scrollLeft).toBe(148);
    // Ctrl+wheel zooms, a sideways wheel scrolls by itself.
    expect(wheel({ deltaY: 100, ctrlKey: true })).toBe(false);
    expect(wheel({ deltaY: 10, deltaX: 80 })).toBe(false);
    expect(el.scrollLeft).toBe(148);
    // At its end nothing moves: the wheel is not taken.
    el.scrollLeft = 9999;
    expect(wheel({ deltaY: 100 })).toBe(false);
    expect(wheel({ deltaY: -100 })).toBe(true);
    // Right to left, down goes toward the end too: the other way.
    el.style.direction = "rtl";
    expect(wheel({ deltaY: -100 })).toBe(true);
    expect(el.scrollLeft).toBe(700);
  });

  it("finds the tab an arrow, Home or End moves the focus to", () => {
    const el = strip();
    const to = (from: number, init: KeyboardEventInit) => {
      tab(el, from).focus();
      return keyTarget(el, new KeyboardEvent("keydown", init))?.dataset.key ?? null;
    };
    expect(to(0, { key: "ArrowRight" })).toBe("t1");
    expect(to(0, { key: "ArrowLeft" })).toBe("t9");
    expect(to(4, { key: "Home" })).toBe("t0");
    expect(to(4, { key: "End" })).toBe("t9");
    expect(to(4, { key: "a" })).toBeNull();
    // Alt+Shift+arrows move the tab itself (the keymap's).
    expect(to(4, { key: "ArrowRight", altKey: true, shiftKey: true })).toBeNull();
    el.style.direction = "rtl";
    expect(to(4, { key: "ArrowLeft" })).toBe("t5");
  });
});

describe("the open tab brought back", () => {
  it("only when the shown tabs' sequence or the open tab changes, not for a new list of the same tabs", () => {
    const keys = Array.from({ length: 10 }, (_, i) => `t${String(i)}`);
    const el = document.createElement("div");
    for (const k of keys) {
      const a = document.createElement("a");
      a.dataset.key = k;
      el.append(a);
    }
    document.body.append(el);
    lay(el, 300);
    const [order, setOrder] = createSignal<readonly string[]>(keys);
    const [current, setCurrent] = createSignal<string | null>("t5");
    createRoot((done) => {
      dispose = done;
      createStripView(current, order).ref(el);
    });
    const tab = (k: string) => el.querySelector<HTMLElement>(`[data-key="${k}"]`) as HTMLElement;
    expect(inView(el, tab("t5"))).toBe(true);
    // The person scrolls it away; the plugins' list changes for something else: the strip stays.
    el.scrollLeft = 0;
    setOrder([...keys]);
    expect(el.scrollLeft).toBe(0);
    setOrder([...keys].reverse());
    expect(inView(el, tab("t5"))).toBe(true);
    el.scrollLeft = 0;
    setCurrent("t9");
    expect(inView(el, tab("t9"))).toBe(true);
  });
});

describe("the header's tabs", () => {
  function mount(address: string) {
    world.snapshot = snapshot();
    navigate(address);
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(HeaderTabs, { slug: "dev" }), host);
    const strip = host.querySelector<HTMLElement>('[data-part="tab-strip"]');
    if (!strip) throw new Error("no strip was drawn");
    lay(strip, 300);
    const resize = () => { for (const changed of world.resized) changed(); };
    resize();
    const tab = (segment: string) => strip.querySelector<HTMLAnchorElement>(`[data-tab="${segment}"]`) as HTMLAnchorElement;
    const all = host.querySelector<HTMLButtonElement>("#all-tabs") as HTMLButtonElement;
    return { host, strip, tab, all, resize };
  }
  const stops = (strip: HTMLElement) => [...strip.querySelectorAll<HTMLElement>('[tabindex="0"]')].map((t) => t.dataset.tab);

  it("come in the default order, the open one in view and the strip's one Tab stop", () => {
    const t = mount("/w/dev/terminal");
    expect([...t.strip.querySelectorAll<HTMLElement>("[data-tab]")].map((x) => x.dataset.tab))
      .toEqual(["dashboard", "files", "git", "runner", "terminal", "wiki", "notes", "zed", "lab"]);
    expect(inView(t.strip, t.tab("terminal"))).toBe(true);
    expect(t.strip.scrollLeft).toBe(500 - 300 + FADE_PX);
    expect(t.strip.dataset.more).toBe("both");
    expect(stops(t.strip)).toEqual(["terminal"]);
    expect(t.all.hasAttribute("aria-current")).toBe(false);
    expect(t.all.getAttribute("aria-label")).toBe("All tabs");
  });

  it("lets the person scroll the open tab away: All tabs stands for it, and a resize does not bring it back", () => {
    const t = mount("/w/dev/git");
    expect(inView(t.strip, t.tab("git"))).toBe(true);
    t.strip.scrollLeft = 600;
    expect(t.all.getAttribute("aria-current")).toBe("page");
    expect(t.all.getAttribute("aria-label")).toBe("All tabs: git is open, scrolled out of view in the strip");
    expect(t.all.querySelector('[data-tab="git"]')).not.toBeNull();
    t.resize();
    expect(t.strip.scrollLeft).toBe(600);
    // Scrolled back by hand, the strip follows its size again.
    t.strip.scrollLeft = 0;
    expect(t.all.hasAttribute("aria-current")).toBe(false);
    lay(t.strip, 250);
    t.resize();
    expect(inView(t.strip, t.tab("git"))).toBe(true);
    // The address moves: the open tab comes into view, wherever the strip was.
    t.strip.scrollLeft = 0;
    navigate("/w/dev/lab");
    expect(inView(t.strip, t.tab("lab"))).toBe(true);
    expect(t.strip.dataset.more).toBe("start");
    expect(t.all.hasAttribute("aria-current")).toBe(false);
  });

  it("brings the open tab back once a strip too narrow to show it has room again", () => {
    const t = mount("/w/dev/git");
    lay(t.strip, 24);
    t.resize();
    // No room for the tab clear of the fades: All tabs stands for it meanwhile.
    expect(t.all.getAttribute("aria-current")).toBe("page");
    lay(t.strip, 300);
    t.resize();
    expect(inView(t.strip, t.tab("git"))).toBe(true);
    expect(t.all.hasAttribute("aria-current")).toBe(false);
  });

  it("moves the focus with the arrows, Home and End, each tab brought into view", () => {
    const t = mount("/w/dev/dashboard");
    t.tab("dashboard").focus();
    expect(key(t.tab("dashboard"), { key: "End" }).defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(t.tab("lab"));
    expect(inView(t.strip, t.tab("lab"))).toBe(true);
    // The focused tab is the Tab stop while focus is in the strip; the open one again once it left.
    expect(stops(t.strip)).toEqual(["lab"]);
    expect(t.all.getAttribute("aria-current")).toBe("page");
    key(t.tab("lab"), { key: "ArrowRight" });
    expect(document.activeElement).toBe(t.tab("dashboard"));
    expect(key(t.tab("dashboard"), { key: "ArrowRight", altKey: true, shiftKey: true }).defaultPrevented).toBe(false);
    expect(key(t.tab("dashboard"), { key: "Enter" }).defaultPrevented).toBe(false);
    key(t.tab("dashboard"), { key: "ArrowRight" });
    t.all.focus();
    expect(stops(t.strip)).toEqual(["dashboard"]);
    // With the open tab hidden, the last focused one is the stop.
    t.host.querySelector<HTMLElement>("#all-tabs")?.click();
    document.querySelector<HTMLElement>('[role="option"] [data-action="hide-tab"]')?.click();
    expect(stops(t.strip)).toEqual(["files"]);
  });

  it("greys Reset order while the order is the default, and marks experimental rows with the flask", () => {
    const t = mount("/w/dev/git");
    t.all.click();
    const reset = () => document.querySelector<HTMLButtonElement>('[data-action="reset-tab-order"]');
    expect(reset()?.disabled).toBe(true);
    const rows = [...document.querySelectorAll<HTMLElement>('[role="option"]')];
    expect(rows.filter((r) => r.querySelector("[data-experimental]")).map((r) => r.querySelector<HTMLElement>("[data-tab]")?.dataset.tab)).toEqual(["lab"]);
    expect(document.querySelector<HTMLElement>('[data-part="all-tabs-box"]')?.style.maxBlockSize).toBe(`${String(listRoom(0, window.innerHeight))}px`);
    // In that lower box the rows scroll: none is squeezed under its content (the touch size's minimum height would allow it).
    expect(rows.every((r) => r.classList.contains("flex-none"))).toBe(true);
    // The button fills the bar's height, so the list anchored on it opens under the bar.
    expect(t.all.parentElement?.classList.contains("items-stretch")).toBe(true);
    // An order of the person's: Reset order has something to do.
    saveTabPrefs("dev", { order: ["wiki", "git"], hidden: [] });
    expect(reset()?.disabled).toBe(false);
  });
});

describe("the All tabs list's measures and menu", () => {
  it("fits under its button: what the window leaves, 28rem at most, 8rem at least", () => {
    expect(listRoom(44, 800)).toBe(448);
    expect(listRoom(150, 500)).toBe(500 - 150 - 38);
    expect(listRoom(150, 200)).toBe(128);
  });

  it("greys a row's Reset order while the order is the default", () => {
    const act = { toggle: () => undefined, reset: () => undefined };
    const reset = (defaultOrder: boolean) => allTabsEntries({ title: "Git", hidden: false, defaultOrder }, act).find((e) => typeof e === "object" && "id" in e && e.id === "reset-tab-order");
    expect(reset(true)).toMatchObject({ disabled: true });
    expect(reset(false)).toMatchObject({ disabled: false });
  });
});
