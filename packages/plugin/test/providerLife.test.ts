// `@papote/plugin/provider`: the drawing helpers, the services part, the tab's actions and the
// life of the tab, the panel and the refresher, with the SDK's hooks stood in for.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { MutationRecord } from "../src/protocol";
import type { Look } from "../src/provider/draw";

type Fn = (...args: never[]) => unknown;
const hooks = vi.hoisted(() => ({
  init: null as Fn | null,
  env: null as Fn | null,
  context: null as Fn | null,
  events: new Map<string, Fn>(),
  sent: [] as unknown[],
  asked: [] as { handler: string; args: unknown }[],
  answers: new Map<string, unknown>(),
  called: [] as string[],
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
    ask: (handler: string, args: unknown, check: (v: unknown) => unknown, other: string) => {
      hooks.asked.push({ handler, args });
      const answer = hooks.answers.get(handler);
      if (answer instanceof Error) return Promise.resolve({ ok: false, reason: answer.message });
      const value = check(answer);
      return Promise.resolve(value === null ? { ok: false, reason: other } : { ok: true, value });
    },
    call: (handler: string) => {
      hooks.called.push(handler);
      return hooks.settings instanceof Error ? Promise.reject(new Error(hooks.settings.message)) : Promise.resolve(hooks.settings);
    },
    poller: (opts: (typeof hooks.pollers)[number]["opts"]) => {
      const p = { opts, start: 0, stop: 0 };
      hooks.pollers.push(p);
      return { start: () => { p.start++; }, stop: () => { p.stop++; } };
    },
  };
});

vi.stubGlobal("postMessage", () => undefined);
vi.stubGlobal("addEventListener", () => undefined);

const { el, Region, setProp } = await import("../src/view/index.js");
const draw = await import("../src/provider/draw.js");
const shared = await import("../src/provider/shared.js");
const { servicesPart, startPanel } = await import("../src/provider/panel.js");
const { drawSource, statusAside, tabActions, startTab } = await import("../src/provider/tab.js");
const { startRefresher } = await import("../src/provider/refresher.js");
const { createStrings } = await import("../src/provider/strings.js");
const { DEFAULT_REFRESH_MINUTES } = await import("../src/provider/types.js");

const EN = {
  reading: "Reading the thing…", servicesHeading: "Services", svcFailed: "Failed: {reason}", svcLink: "Status page",
  "svc.down": "Down", justNow: "just now", hi: "Hi <b>{name}</b> {n}",
} as const;
const s = createStrings<keyof typeof EN, "svc">("en", EN, { en: EN });
const look = (status: string): Look => ({ state: status === "operational" ? "succeeded" : "error" });
const comp = (status: string) => ({ name: `svc-${status}`, status });
const statusRead = (over: Record<string, unknown> = {}) => ({
  readAt: 0,
  status: { indicator: "none", url: "https://own.example/", components: [comp("operational"), comp("down")], incidents: [], ...over },
});
const ok = <T>(value: T) => ({ state: "ok", value }) as const;

beforeEach(() => {
  hooks.init = hooks.env = hooks.context = null;
  hooks.events.clear();
  hooks.sent.length = 0;
  hooks.asked.length = 0;
  hooks.answers.clear();
  hooks.called.length = 0;
  hooks.settings = null;
  hooks.pollers.length = 0;
});
afterEach(() => {
  vi.restoreAllMocks();
});

describe("reading a source", () => {
  it("gives the checked value, boxed so a null is a real value", async () => {
    hooks.answers.set("quota.read", null);
    expect(await draw.readSource("quota.read", { a: 1 }, (v) => v as null)).toEqual({ state: "ok", value: null });
    expect(hooks.asked[0]).toEqual({ handler: "quota.read", args: { a: 1 } });
  });

  it("fails with the reason of the backend, or when the answer is not what it should be", async () => {
    hooks.answers.set("quota.read", new Error("boom"));
    expect(await draw.readSource("quota.read", {}, () => 1)).toEqual({ state: "failed", reason: "boom" });
    hooks.answers.set("quota.read", 3);
    const other = await draw.readSource("quota.read", {}, () => undefined);
    expect(other).toMatchObject({ state: "failed" });
  });

  it("reads the status, with fresh only when asked", async () => {
    hooks.answers.set("status.read", statusRead());
    const isRead = (v: unknown): v is ReturnType<typeof statusRead> => typeof v === "object";
    expect((await draw.readStatusAs(isRead)).state).toBe("ok");
    await draw.readStatusAs(isRead, true);
    expect(hooks.asked.map((a) => a.args)).toEqual([{}, { fresh: true }]);
    hooks.answers.set("status.read", 5);
    expect((await draw.readStatusAs(isRead)).state).toBe("failed");
  });

  it("picks a field of an object, undefined of anything else", () => {
    expect(draw.field({ a: 1 }, "a")).toBe(1);
    expect(draw.field(null, "a")).toBeUndefined();
    expect(draw.field("x", "a")).toBeUndefined();
  });

  it("reads the refresh setting, null when the read fails", async () => {
    hooks.settings = { refreshMinutes: 5 };
    expect(await draw.readRefreshMinutes()).toEqual({ refreshMinutes: 5 });
    hooks.settings = new Error("no");
    expect(await draw.readRefreshMinutes()).toBeNull();
  });
});

describe("small pieces", () => {
  it("draw the line, the spinner, the failure, the overall line and a service", () => {
    expect(draw.small("x").tag).toBe("ui-text");
    expect(draw.loading(s)).toMatchObject({ tag: "ui-spinner", props: { label: "Reading the thing…" } });
    expect(draw.failure("bad").props).toEqual({ title: "bad" });
    expect(draw.overallRow({ state: "succeeded" }, "fine").tag).toBe("ui-row");
  });

  it("keeps a service's state on the row's first line, at the end: the row never wraps, a long name does", () => {
    const row = draw.serviceRow({ name: "Claude Models on Google Cloud (Anthropic managed)", status: "down" }, s, look);
    expect(row.props).toEqual({ gap: 2, justify: "between", align: "start" });
    expect(row.children).toMatchObject([{ tag: "ui-text", props: {} }, { tag: "ui-status", props: { state: "error" } }]);
    expect(JSON.stringify(row)).toContain("Down");
  });
});

describe("what every provider tab says alike", () => {
  const NOON = new Date(2026, 11, 28, 12, 0, 30).getTime();
  const textOf = (node: unknown) => JSON.stringify(node);

  it("says when the tab's content was read as one time, without seconds, with the day when it was not today", () => {
    expect(shared.updatedText("en-GB", NOON - 3_600_000, NOON)).toBe("Updated 11:00");
    expect(shared.updatedText("en-GB", NOON - 2 * 86_400_000, NOON)).toBe("Updated Sat 12:00");
    expect(shared.updatedText("fr-FR", NOON, NOON)).toBe("Updated 12:00");
    expect(shared.updatedLine("en-GB", NOON, NOON)).toMatchObject({ tag: "ui-text", props: { size: "small", emphasis: "low" } });
    expect(textOf(shared.updatedLine("en-GB", NOON, NOON))).toContain("Updated 12:00");
    expect(textOf(shared.updatedLine("en-GB", null))).not.toContain("Updated");
    expect(textOf(shared.updatedLine("en-GB", Date.now()))).toMatch(/Updated \d\d:\d\d"/);
  });

  it("names the providers' settings as the app does, and links to that page", () => {
    const link = shared.providersLink("en");
    expect(link.props).toEqual({ href: "papote:settings/agents/providers" });
    expect(textOf(link)).toContain("Settings › Agents & models › Providers");
    expect(shared.PROVIDERS).toBe("papote:settings/agents/providers");
  });

  it("ends a backend's sentence with one full stop", () => {
    expect(shared.sentence(" No key: set X ")).toBe("No key: set X.");
    for (const done of ["Set X.", "Really?", "Stop!", "Reading…", ""]) expect(shared.sentence(done)).toBe(done);
  });

  it("draws what is not set up as a state, never a failure: a warning badge, an icon, one sentence with its links", () => {
    expect(shared.notSetUpBadge("en")).toMatchObject({ tag: "ui-status", props: { state: "warning" } });
    expect(textOf(shared.notSetUpBadge("en"))).toContain("Not set up");
    const empty = shared.notSetUp({ title: "No API key yet", icon: "key-round" }, ["Type it in ", shared.providersLink("en"), "."]);
    expect(empty).toMatchObject({ tag: "ui-empty", props: { title: "No API key yet", icon: "key-round" } });
    expect(empty.children).toMatchObject([{ tag: "ui-text", props: { size: "small" }, children: [{}, { tag: "ui-link" }, {}] }]);
    expect(textOf(empty)).not.toMatch(/danger|ui-error-state/);
  });
});

describe("services part", () => {
  let line = el("ui-text", {}, ["overall"]);
  const overall = () => { line = el("ui-text", {}, ["overall"]); return line; };
  const options = { narrow: false, overall, look, statusPage: "https://fallback.example/" };

  it("shows reading and failed", () => {
    expect(servicesPart({ state: "loading" }, s, options).tag).toBe("ui-spinner");
    const failed = servicesPart({ state: "failed", reason: "nope" }, s, options);
    expect(failed.props).toEqual({ title: "Failed: nope" });
  });

  it("shows the overall line only when narrow", () => {
    expect(servicesPart(ok(statusRead() as never), s, { ...options, narrow: true })).toBe(line);
  });

  it("lists troubled services, incidents (linked only over https) and the status link", () => {
    const incidents = [{ name: "linked", url: "https://i.example" }, { name: "plain", url: "http://i.example" }];
    const part = servicesPart(ok(statusRead({ incidents }) as never), s, options);
    const text = JSON.stringify(part);
    expect(text).toContain("svc-down");
    expect(text).not.toContain("svc-operational");
    expect(text).toContain('"href":"https://i.example"');
    expect(text).not.toContain("http://i.example");
    expect(text).toContain("https://own.example/");
  });

  it("titles the part at the default level, which the panel's host shifts under its own title", () => {
    const part = servicesPart(ok(statusRead() as never), s, options);
    const first = part.children[0];
    const heading = first !== undefined && first.kind === "element" ? first : null;
    expect(heading?.tag).toBe("ui-heading");
    expect(heading?.props).toEqual({});
    expect(JSON.stringify(heading)).toContain("Services");
  });

  it("falls back to the status page when the read has no https address, and skips a quiet list", () => {
    const quiet = statusRead({ url: "http://x", components: [comp("operational")] });
    const text = JSON.stringify(servicesPart(ok(quiet as never), s, options));
    expect(text).toContain("https://fallback.example/");
    expect(text).not.toContain("ui-status");
  });
});

describe("tab pieces", () => {
  it("draws a source into a region by its state", () => {
    const region = new Region();
    const done = (v: string) => el("ui-text", {}, [v]);
    drawSource(region, { state: "loading" }, s, done, (r) => r);
    drawSource(region, { state: "failed", reason: "why" }, s, done, (r) => `F ${r}`);
    const records = drawSource(region, ok("fine"), s, done, (r) => r);
    expect(records.map((r) => r.op)).toEqual(["remove", "insert"]);
  });

  it("gives Refresh, the one action, disabled while busy", () => {
    expect(shared.refreshItems(s, false)).toEqual([{ key: "refresh", label: "Refresh", icon: "refresh-cw" }]);
    expect(shared.refreshItems(s, true)[0]).toMatchObject({ disabled: true });
  });

  const page = () => ({
    toolbar: el("ui-page-toolbar", { label: "Toolbar" }), statusLink: el("ui-link", { href: "https://a.example" }), readLine: new Region(),
  });

  it("tells when the status was read, as Updated, and where its page is, once it is read", () => {
    const p = page();
    expect(statusAside(p, { state: "loading" }, s, "https://fb/")).toEqual([]);
    const records = statusAside(p, ok(statusRead() as never), s, "https://fb/");
    expect(records.map((r) => r.op)).toEqual(["insert", "prop"]);
    expect(JSON.stringify(records[0])).toContain("Updated ");
    const own = records[1] as MutationRecord & { value?: unknown };
    expect(JSON.stringify(own)).toContain("https://own.example/");
    const fallback = statusAside(p, ok(statusRead({ url: "http://no" }) as never), s, "https://fb/");
    expect(JSON.stringify(fallback.at(-1))).toContain("https://fb/");
  });

  function actions(current: ReturnType<typeof page> | null) {
    const reads = { all: vi.fn(() => Promise.resolve()), cli: vi.fn(() => Promise.resolve()) };
    const readExtra = vi.fn(() => Promise.resolve());
    const drawCli = vi.fn((): MutationRecord[] => []);
    const a = tabActions({ page: () => current, strings: () => s, reads, readExtra, drawCli });
    return { a, reads, readExtra, drawCli };
  }

  it("refreshes everything, the CLI's detection included, with the button disabled meanwhile, then enabled", async () => {
    const { a, reads, readExtra, drawCli } = actions(page());
    const running = a.refreshNow();
    expect(a.looking()).toBe(true);
    await running;
    expect(a.looking()).toBe(false);
    expect(reads.all).toHaveBeenCalledWith(true, false);
    expect(reads.cli).toHaveBeenCalledWith(true);
    expect(readExtra).toHaveBeenCalledTimes(1);
    expect(drawCli).toHaveBeenCalledTimes(2);
    const items = hooks.sent.map((r) => (r as { value?: { disabled?: boolean }[] }).value?.[0]?.disabled);
    expect(items).toEqual([true, undefined]);
    await a.readAll(false);
    expect(reads.all).toHaveBeenLastCalledWith(false, true);
  });

  it("does nothing when there is no page, or when a refresh runs already, under its old name too", async () => {
    const none = actions(null);
    await none.a.refreshNow();
    expect(none.reads.all).not.toHaveBeenCalled();
    expect(none.reads.cli).not.toHaveBeenCalled();
    const run = actions(page());
    const first = run.a.refreshNow();
    await run.a.detect();
    await first;
    expect(run.reads.all).toHaveBeenCalledTimes(1);
    expect(run.reads.cli).toHaveBeenCalledTimes(1);
  });

  it("reads the extra source again only once the CLI is known, and leaves the CLI out of the reads meanwhile", async () => {
    const { a, reads, readExtra } = actions(page());
    let release: () => void = () => undefined;
    reads.cli.mockImplementationOnce(() => new Promise<void>((resolve) => { release = resolve; }));
    const running = a.refreshNow();
    await a.readAll(true);
    expect(reads.all).toHaveBeenLastCalledWith(true, false);
    expect(readExtra).not.toHaveBeenCalled();
    release();
    await running;
    expect(readExtra).toHaveBeenCalledTimes(1);
  });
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
