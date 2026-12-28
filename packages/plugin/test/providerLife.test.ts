// `@papote/plugin/provider`: the drawing helpers, the services part and the tab's pieces and actions,
// with the SDK's hooks stood in for. The life of the tab, the panel and the refresher is in providerRuntime.test.ts.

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

const { el, Region } = await import("../src/view/index.js");
const draw = await import("../src/provider/draw.js");
const { servicesPanelPage, servicesPart } = await import("../src/provider/panel.js");
const { drawSource, drawStatusSource, refreshItems, statusAside, tabActions } = await import("../src/provider/tab.js");
const { createStrings } = await import("../src/provider/strings.js");

const EN = {
  reading: "Reading", servicesHeading: "Services", svcFailed: "Failed: {reason}", svcLink: "Status page", readAt: "Read at {time}", refresh: "Refresh",
  "svc.down": "Down", justNow: "just now",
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
    expect(draw.loading(s).props).toEqual({ label: "Reading" });
    expect(draw.failure("bad").props).toEqual({ title: "bad" });
    expect(draw.overallRow({ state: "succeeded" }, "fine").tag).toBe("ui-row");
    const row = draw.serviceRow(comp("down"), s, look);
    expect(JSON.stringify(row)).toContain("Down");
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

  it("lays the panel out in a column, or in a grid that keeps both columns, the link closing the services", () => {
    const link = el("ui-link", { href: "https://tab.example" }, ["Open"]);
    const narrow = servicesPanelPage(true, link);
    expect(narrow.root.tag).toBe("ui-stack");
    expect(narrow.root.children).toHaveLength(3);
    const wide = servicesPanelPage(false, el("ui-link", { href: "https://tab.example" }, ["Open"]));
    expect(wide.root.tag).toBe("ui-grid");
    expect(wide.root.props).toMatchObject({ columns: 2, fold: false });
    expect(wide.servicesBox).not.toBe(wide.cliBox);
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

  it("gives Refresh, disabled while busy", () => {
    expect(refreshItems(s, false)).toEqual([{ key: "refresh", label: "Refresh", icon: "refresh-cw" }]);
    expect(refreshItems(s, true)[0]).toMatchObject({ disabled: true });
  });

  const page = () => ({
    toolbar: el("ui-page-toolbar", { label: "Toolbar" }), lookAgain: el("ui-button", {}), statusLink: el("ui-link", { href: "https://a.example" }),
    readLine: new Region(),
  });

  it("tells when the status was read and where its page is, once it is read", () => {
    const p = page();
    expect(statusAside(p, { state: "loading" }, s, "https://fb/")).toEqual([]);
    const records = statusAside(p, ok(statusRead() as never), s, "https://fb/");
    expect(records.map((r) => r.op)).toEqual(["insert", "prop"]);
    const own = records[1] as MutationRecord & { value?: unknown };
    expect(JSON.stringify(own)).toContain("https://own.example/");
    const fallback = statusAside(p, ok(statusRead({ url: "http://no" }) as never), s, "https://fb/");
    expect(JSON.stringify(fallback.at(-1))).toContain("https://fb/");
  });

  it("draws the status into the services body, with the failure in the plugin's words and the aside once read", () => {
    const p = { ...page(), statusBody: new Region() };
    const done = (v: unknown) => el("ui-text", {}, [String(v)]);
    expect(JSON.stringify(drawStatusSource(p, { state: "failed", reason: "nope" }, s, done, "https://fb/"))).toContain("Failed: nope");
    const records = drawStatusSource(p, ok(statusRead() as never), s, done, "https://fb/");
    expect(records.map((r) => r.op)).toEqual(["remove", "insert", "insert", "prop"]);
  });

  it("looks again without a second source to read", async () => {
    const reads = { all: vi.fn(() => Promise.resolve()), cli: vi.fn(() => Promise.resolve()) };
    const a = tabActions({ page: () => page(), strings: () => s, reads, drawCli: () => [] });
    await a.detect();
    expect(reads.cli).toHaveBeenCalledWith(true);
  });

  function actions(current: ReturnType<typeof page> | null) {
    const reads = { all: vi.fn(() => Promise.resolve()), cli: vi.fn(() => Promise.resolve()) };
    const readExtra = vi.fn(() => Promise.resolve());
    const drawCli = vi.fn((): MutationRecord[] => []);
    const a = tabActions({ page: () => current, strings: () => s, reads, readExtra, drawCli });
    return { a, reads, readExtra, drawCli };
  }

  it("refreshes with the button disabled meanwhile, then enabled", async () => {
    const { a, reads } = actions(page());
    await a.refreshNow();
    expect(reads.all).toHaveBeenCalledWith(true, true);
    const items = hooks.sent.map((r) => (r as { value?: { disabled?: boolean }[] }).value?.[0]?.disabled);
    expect(items).toEqual([true, undefined]);
  });

  it("does nothing when there is no page, or when a refresh runs already", async () => {
    const none = actions(null);
    await none.a.refreshNow();
    await none.a.detect();
    expect(none.reads.all).not.toHaveBeenCalled();
    expect(none.reads.cli).not.toHaveBeenCalled();
    const run = actions(page());
    const first = run.a.refreshNow();
    await run.a.refreshNow();
    await first;
    expect(run.reads.all).toHaveBeenCalledTimes(1);
  });

  it("looks again: reads the CLI with detection, then the extra source, the CLI left out of the reads meanwhile", async () => {
    const { a, reads, readExtra, drawCli } = actions(page());
    const running = a.detect();
    expect(a.looking()).toBe(true);
    await a.detect();
    expect(reads.cli).toHaveBeenCalledTimes(1);
    await running;
    expect(a.looking()).toBe(false);
    expect(reads.cli).toHaveBeenCalledWith(true);
    expect(readExtra).toHaveBeenCalledTimes(1);
    expect(drawCli).toHaveBeenCalledTimes(2);
    await a.readAll(false);
    expect(reads.all).toHaveBeenLastCalledWith(false, true);
  });

  it("leaves the CLI to a Look again that runs", async () => {
    const { a, reads } = actions(page());
    let release: () => void = () => undefined;
    reads.cli.mockImplementationOnce(() => new Promise<void>((resolve) => { release = resolve; }));
    const running = a.detect();
    await a.readAll(true);
    expect(reads.all).toHaveBeenCalledWith(true, false);
    release();
    await running;
  });
});
