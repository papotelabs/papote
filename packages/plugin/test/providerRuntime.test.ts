// `@papote/plugin/provider`: the life of the tab, the panel and the refresher, with the SDK's hooks
// stood in for. The drawing helpers and the tab's actions are in providerLife.test.ts.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { MutationRecord } from "../src/protocol";

type Fn = (...args: never[]) => unknown;
const hooks = vi.hoisted(() => ({
  init: null as Fn | null,
  env: null as Fn | null,
  context: null as Fn | null,
  events: new Map<string, Fn>(),
  sent: [] as unknown[],
  settings: null as Error | { refreshMinutes: number } | null,
  pollers: [] as { opts: { read(): Promise<unknown>; onError(e: unknown): void; everyMs(): number }; start: number; stop: number }[],
}));

vi.mock("../src/view/index.js", async (importActual) => {
  const actual = await importActual<typeof import("../src/view/index.js")>();
  return {
    ...actual,
    onInit: (fn: Fn) => { hooks.init = fn; },
    onEnvironmentChange: (fn: Fn) => { hooks.env = fn; },
    onContext: (fn: Fn) => { hooks.context = fn; },
    onViewEvent: (name: string, fn: Fn) => { hooks.events.set(name, fn); },
    send: (...records: unknown[]) => { hooks.sent.push(...records); },
    call: () => (hooks.settings instanceof Error ? Promise.reject(new Error(hooks.settings.message)) : Promise.resolve(hooks.settings)),
    poller: (opts: (typeof hooks.pollers)[number]["opts"]) => {
      const p = { opts, start: 0, stop: 0 };
      hooks.pollers.push(p);
      return { start: () => { p.start++; }, stop: () => { p.stop++; } };
    },
  };
});

vi.stubGlobal("postMessage", () => undefined);
vi.stubGlobal("addEventListener", () => undefined);

const { el, setProp } = await import("../src/view/index.js");
const { startPanel } = await import("../src/provider/panel.js");
const { startTab } = await import("../src/provider/tab.js");
const { startRefresher } = await import("../src/provider/refresher.js");
const { createStrings } = await import("../src/provider/strings.js");
const { DEFAULT_REFRESH_MINUTES } = await import("../src/provider/types.js");

const EN = { hi: "Hi <b>{name}</b> {n}", justNow: "just now" } as const;
const s = createStrings<keyof typeof EN, "svc">("en", EN, { en: EN });

beforeEach(() => {
  hooks.init = hooks.env = hooks.context = null;
  hooks.events.clear();
  hooks.sent.length = 0;
  hooks.settings = null;
  hooks.pollers.length = 0;
});
afterEach(() => {
  vi.restoreAllMocks();
});

describe("the tab's life", () => {
  const make = () => {
    const h = {
      name: "p", strings: vi.fn((locale: string) => ({ locale })), setStrings: vi.fn(), drawPage: vi.fn((): MutationRecord[] => []),
      readAll: vi.fn(() => Promise.resolve()), setEvery: vi.fn(),
    };
    startTab(h);
    return h;
  };

  it("draws again on a new locale only", () => {
    const h = make();
    (hooks.env as unknown as (e: { locale: string }, c: string[]) => void)({ locale: "fr" }, ["theme"]);
    expect(h.setStrings).not.toHaveBeenCalled();
    (hooks.env as unknown as (e: { locale: string }, c: string[]) => void)({ locale: "fr" }, ["locale"]);
    expect(h.setStrings).toHaveBeenCalledWith({ locale: "fr" });
    expect(h.drawPage).toHaveBeenCalledTimes(1);
  });

  it("draws, starts the refresher and reads when initialised", async () => {
    const h = make();
    await (hooks.init as unknown as (c: object, i: { locale: string }) => Promise<void>)({}, { locale: "de" });
    expect(h.setStrings).toHaveBeenCalledWith({ locale: "de" });
    expect(h.readAll).toHaveBeenCalledWith(false);
    expect(hooks.pollers).toHaveLength(1);
    expect(h.setEvery).toHaveBeenCalledWith(DEFAULT_REFRESH_MINUTES);
  });

  it("leaves the reads again to the plugin's own when it has one", async () => {
    const startReads = vi.fn<(read: () => Promise<void>) => void>();
    const h = { name: "p", strings: (locale: string) => ({ locale }), setStrings: vi.fn(), drawPage: () => [], readAll: vi.fn(() => Promise.resolve()), startReads };
    startTab(h);
    await (hooks.init as unknown as (c: object, i: { locale: string }) => Promise<void>)({}, { locale: "en" });
    expect(hooks.pollers).toHaveLength(0);
    expect(startReads).toHaveBeenCalledTimes(1);
    await startReads.mock.calls[0]?.[0]();
    expect(h.readAll).toHaveBeenCalledWith(false);
  });
});

describe("the panel's life", () => {
  const make = (columns = 2) => {
    let cols = columns;
    const h = {
      name: "p", strings: vi.fn((locale: string) => ({ locale })), setStrings: vi.fn(), columns: () => cols,
      setColumns: vi.fn((c: number) => { cols = c; }), redraw: vi.fn(), readAll: vi.fn(() => Promise.resolve()),
    };
    startPanel(h);
    return h;
  };

  it("redraws on a new width only", () => {
    const h = make();
    (hooks.context as unknown as (c: object) => void)({ columns: 2 });
    expect(h.redraw).not.toHaveBeenCalled();
    (hooks.context as unknown as (c: object) => void)({ columns: 3 });
    expect(h.setColumns).toHaveBeenCalledWith(3);
    expect(h.redraw).toHaveBeenCalledTimes(1);
  });

  it("redraws on a new locale only", () => {
    const h = make();
    (hooks.env as unknown as (e: { locale: string }, c: string[]) => void)({ locale: "fr" }, ["theme"]);
    expect(h.redraw).not.toHaveBeenCalled();
    (hooks.env as unknown as (e: { locale: string }, c: string[]) => void)({ locale: "fr" }, ["locale"]);
    expect(h.setStrings).toHaveBeenCalledWith({ locale: "fr" });
    expect(h.redraw).toHaveBeenCalledTimes(1);
  });

  it("draws and reads when initialised", async () => {
    const h = make();
    await (hooks.init as unknown as (c: object, i: { locale: string }) => Promise<void>)({ columns: 3 }, { locale: "en" });
    expect(h.setColumns).toHaveBeenCalledWith(3);
    expect(h.redraw).toHaveBeenCalled();
    expect(h.readAll).toHaveBeenCalledTimes(1);
  });

  it("takes the plugin's columns when the context says none, and its own reads again", async () => {
    const startReads = vi.fn<(read: () => Promise<void>) => void>();
    const h = {
      name: "p", strings: (locale: string) => ({ locale }), setStrings: vi.fn(), columns: () => 1, setColumns: vi.fn(), redraw: vi.fn(),
      readAll: vi.fn(() => Promise.resolve()), defaultColumns: 1, startReads,
    };
    startPanel(h);
    await (hooks.init as unknown as (c: object, i: { locale: string }) => Promise<void>)({}, { locale: "en" });
    expect(h.setColumns).toHaveBeenCalledWith(1);
    expect(hooks.pollers).toHaveLength(0);
    expect(startReads).toHaveBeenCalledWith(h.readAll);
    (hooks.context as unknown as (c: object) => void)({});
    expect(h.redraw).toHaveBeenCalledTimes(1);
  });
});

describe("the refresher", () => {
  const flush = () => new Promise<void>((resolve) => { setTimeout(resolve, 0); });

  it("starts at the default interval and reads each tick", async () => {
    const tick = vi.fn(() => 1);
    const minutes = vi.fn();
    startRefresher("p", tick, minutes);
    const p = hooks.pollers[0];
    expect(minutes).toHaveBeenCalledWith(DEFAULT_REFRESH_MINUTES);
    expect(p?.opts.everyMs()).toBe(DEFAULT_REFRESH_MINUTES * 60_000);
    expect(await p?.opts.read()).toBeUndefined();
    expect(tick).toHaveBeenCalledTimes(1);
  });

  it("logs a failed refresh with the plugin's name", () => {
    const error = vi.spyOn(console, "error").mockImplementation(() => undefined);
    startRefresher("gem", () => 1, () => undefined);
    const e = new Error("x");
    hooks.pollers[0]?.opts.onError(e);
    expect(error).toHaveBeenCalledWith("%s: the refresh failed", "gem", e);
  });

  it("takes the interval of the setting once read, restarting the poll", async () => {
    hooks.settings = { refreshMinutes: 20 };
    const minutes = vi.fn();
    startRefresher("p", () => 1, minutes);
    await flush();
    expect(minutes).toHaveBeenLastCalledWith(20);
    expect(hooks.pollers[0]?.opts.everyMs()).toBe(1_200_000);
    expect(hooks.pollers[0]?.stop).toBe(2);
  });

  it("keeps the default when the setting is the default or unreadable", async () => {
    hooks.settings = { refreshMinutes: DEFAULT_REFRESH_MINUTES };
    const minutes = vi.fn();
    startRefresher("p", () => 1, minutes);
    await flush();
    expect(minutes).toHaveBeenCalledTimes(1);
    hooks.settings = new Error("no");
    startRefresher("p", () => 1, minutes);
    await flush();
    expect(minutes).toHaveBeenCalledTimes(2);
  });

  it("follows the settings event, ignoring a wrong value", () => {
    const minutes = vi.fn();
    startRefresher("p", () => 1, minutes);
    const event = hooks.events.get("settings") as unknown as (d: unknown) => void;
    event({ refreshMinutes: 30 });
    expect(minutes).toHaveBeenLastCalledWith(30);
    event({ refreshMinutes: 0 });
    expect(minutes).toHaveBeenCalledTimes(2);
  });
});

describe("strings with rich parts", () => {
  it("fills the rich text with formatted variables and parts", () => {
    const parts = { b: (c: string) => el("ui-text", {}, [c]) };
    const rich = s.rich("hi", parts as never, { name: "Ada", n: 1234 });
    expect(JSON.stringify(rich)).toContain("Ada");
    expect(JSON.stringify(rich)).toContain("1,234");
    expect(s.rich("hi", {})).toBeDefined();
  });

  it("says a key that has no words as is, with a plural that has no form", () => {
    expect(s.t("nope" as never)).toBe("nope");
    expect(s.plural("nope" as never, 2)).toBe("nope");
    expect(s.time(0)).toMatch(/\d/);
  });
});

// setProp stays reachable from the SDK untouched by the stand-ins.
it("keeps the SDK's own record builders", () => {
  expect(setProp(el("ui-link", { href: "https://b.example" }), "href", "https://a.example").op).toBe("prop");
});
