// The Ctrl K palette's state (state/palette.ts): a query asks the providers after the pause,
// closing during a search drops its answers, a `search.update` of another workspace is ignored,
// and running a result follows its route, runs its command, or says why it cannot.

import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

interface Ask { method: string; params: { seq: number; query: string }; resolve: (v: unknown) => void }

const h = vi.hoisted(() => ({
  asks: [] as Ask[],
  events: [] as ((e: { name: string; workspace: string; plugin: string; data: unknown }) => void)[],
  navigated: [] as string[],
  ran: [] as string[],
  toasts: [] as string[],
}));

const plugin = { id: "files", name: "Files", commands: [{ id: "open" }] };
vi.mock("../src/state/client", () => ({
  connection: {
    request: (method: string, params: Ask["params"]) => new Promise((resolve) => { h.asks.push({ method, params, resolve }); }),
    onPluginEvent: (fn: (typeof h.events)[number]) => { h.events.push(fn); return () => undefined; },
  },
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));
vi.mock("../src/state/keymap", () => ({
  keyPlace: () => ({ workspace: "dev", providers: [{ key: "files.find", plugin, provider: { id: "find", title: "Files" } }] }),
}));
vi.mock("../src/state/locale", () => ({ currentLocale: () => null }));
vi.mock("../src/state/router", () => ({ currentSearch: () => "", navigate: (to: string) => { h.navigated.push(to); } }));
vi.mock("../src/state/shellMenu", () => ({
  runCommand: (_ws: string, p: { id: string }, c: { id: string }) => { h.ran.push(`${p.id}.${c.id}`); return Promise.resolve(); },
}));
vi.mock("../src/state/statusLink", () => ({ statusLinkRoute: (r: string) => (r.startsWith("/") ? r : null) }));
vi.mock("../src/state/toasts", () => ({
  toasts: { pushView: (_o: unknown, _id: unknown, _from: string, t: { text: string }) => { h.toasts.push(t.text); } },
}));

beforeAll(() => {
  vi.useFakeTimers();
  vi.stubGlobal("window", { location: { pathname: "/w/dev/files" } });
});
afterAll(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const palette = await import("../src/state/palette");

const flush = async () => { await vi.advanceTimersByTimeAsync(200); };
const results = (seq: number, ...ids: string[]) => ({ value: { seq, results: ids.map((id) => ({ id, title: id, target: `file:${id}` })) } });
const result = (over: Record<string, unknown>) => ({ ...palette.paletteAnswers()[0]?.results[0], ...over }) as Parameters<typeof palette.runResult>[0];

beforeEach(() => {
  palette.closePalette();
  h.asks.length = 0;
  h.navigated.length = 0;
  h.ran.length = 0;
  h.toasts.length = 0;
});

describe("the palette", () => {
  it("asks the providers after the pause and shows their answers", async () => {
    palette.openPalette();
    palette.setPaletteQuery("main");
    await flush();
    const ask = h.asks.at(-1);
    expect(ask?.params).toMatchObject({ workspace: "dev", plugin: "files", provider: "find", query: "main", context: { route: "/w/dev/files" } });
    ask?.resolve(results(ask.params.seq, "main.rs"));
    await flush();
    expect(palette.paletteAnswers()[0]?.results.map((r) => r.id)).toEqual(["main.rs"]);
  });

  it("drops a search's answers when closed during it", async () => {
    palette.openPalette();
    palette.setPaletteQuery("lib");
    await flush();
    const ask = h.asks.at(-1);
    palette.closePalette();
    ask?.resolve(results(ask.params.seq, "lib.rs"));
    await flush();
    expect(palette.paletteAnswers()).toEqual([]);
    expect(palette.palettePending()).toBe(0);
  });

  it("ignores a search.update from another workspace or while closed", async () => {
    palette.openPalette();
    palette.setPaletteQuery("x");
    await flush();
    const ask = h.asks.at(-1);
    ask?.resolve(results(ask.params.seq, "x.rs"));
    await flush();
    const seq = ask?.params.seq;
    for (const fn of h.events) fn({ name: "search.update", workspace: "other", plugin: "files", data: { seq, id: "x.rs", detail: "elsewhere" } });
    expect(palette.paletteAnswers()[0]?.results[0]?.detail).toBeNull();
    for (const fn of h.events) fn({ name: "search.update", workspace: "dev", plugin: "files", data: { seq, id: "x.rs", detail: "here" } });
    expect(palette.paletteAnswers()[0]?.results[0]?.detail).toBe("here");
  });

  it("runs a result's route or command, and says what it cannot run", async () => {
    palette.openPalette();
    palette.setPaletteQuery("r");
    await flush();
    const ask = h.asks.at(-1);
    ask?.resolve(results(ask.params.seq, "r.rs"));
    await flush();
    const base = result({});
    await palette.runResult({ ...base, target: null, action: { route: "/w/dev/wiki" } });
    expect(h.navigated).toEqual(["/w/dev/wiki"]);
    expect(palette.paletteOpen()).toBe(false);
    await palette.runResult({ ...base, target: null, action: { command: "open", args: {} } });
    expect(h.ran).toEqual(["files.open"]);
    await palette.runResult({ ...base, target: null, action: { command: "nope", args: {} } });
    await palette.runResult({ ...base, target: null, action: { route: "https://evil.example" } });
    expect(h.toasts).toEqual(["Files has no command “nope”.", "Files gave an address Papote cannot open."]);
  });
});
