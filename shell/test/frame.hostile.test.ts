// A render frame that posts malformed messages (src/plugins/frameHost.ts). The frame runs a
// plugin's module, so everything it posts is hostile: wrong types, prototype-named keys, huge
// text, answers for draws nobody asked, the same answer twice, answers after it was stopped.
// None may throw in the shell, settle a draw it does not answer, or leave a draw hanging.

import { describe, expect, it } from "vitest";
import { FRAME_DRAW_MS, FrameHost, MAX_FRAME_SVG, frameListener, type FrameDeps } from "../src/plugins/frameHost";

/** A fake page: one frame at a time, its messages recorded, timers run by hand. */
function fakePage() {
  const sent: Record<string, unknown>[] = [];
  let hear: ((data: unknown) => void) | null = null;
  let removed = 0;
  let now = 0;
  const timers = new Map<number, { at: number; run: () => void }>();
  let nextTimer = 0;
  const deps: FrameDeps = {
    load: () => Promise.resolve("export function draw() {}"),
    mount: (_url, onMessage) => {
      hear = onMessage;
      return { post: (m) => { sent.push(m as Record<string, unknown>); }, remove: () => { removed += 1; } };
    },
    setTimeout: (run, ms) => { timers.set(++nextTimer, { at: now + ms, run }); return nextTimer; },
    clearTimeout: (h) => { timers.delete(h as number); },
  };
  const tick = async () => { for (let i = 0; i < 6; i++) await Promise.resolve(); };
  return {
    host: new FrameHost(deps, "papote-frame://localhost/"),
    sent,
    /** What the frame posts, however malformed. */
    raw: async (m: unknown) => { hear?.(m); await tick(); },
    say: async (m: Record<string, unknown>) => { hear?.({ papoteFrame: 1, ...m }); await tick(); },
    advance: async (ms: number) => {
      now += ms;
      for (const [id, t] of [...timers]) if (t.at <= now) { timers.delete(id); t.run(); }
      await tick();
    },
    tick,
    removed: () => removed,
    pendingTimers: () => timers.size,
  };
}

const key = { workspace: "dev", plugin: "evil", frame: "dist/draw.js" };
const ask = { lang: "mermaid", source: "graph TD; A-->B", theme: { dark: false } };
const BIDI = "\u202E\u2066\u2069";

/** A frame started and loaded, with one draw asked. */
async function drawing() {
  const page = fakePage();
  const result = page.host.draw(key, ask);
  const settled: { svg?: string; error?: string } = {};
  result.then((svg) => { settled.svg = svg; }, (e: unknown) => { settled.error = e instanceof Error ? e.message : String(e); });
  await page.tick();
  await page.say({ kind: "ready", frozen: false });
  await page.say({ kind: "loaded" });
  expect(page.sent.at(-1)).toMatchObject({ kind: "draw", id: 1 });
  return { page, result, settled };
}

describe("a frame that posts malformed messages", () => {
  it("is ignored for anything that is not a record of its protocol, and the draw waits on", async () => {
    const { page, settled } = await drawing();
    const junk: unknown[] = [null, undefined, 0, NaN, "drawn", true, [], [1, 2], () => 1, Symbol("x"), {}, { kind: "drawn", id: 1, svg: "<svg/>" }, { papoteFrame: 2, kind: "drawn", id: 1, svg: "<svg/>" },
      { papoteFrame: "1", kind: "drawn", id: 1, svg: "<svg/>" }, { papoteFrame: 1 }, { papoteFrame: 1, kind: 5 }, { papoteFrame: 1, kind: ["drawn"] }, JSON.parse('{"papoteFrame":1,"__proto__":{"kind":"drawn","id":1,"svg":"x"}}')];
    for (const m of junk) await page.raw(m);
    expect(settled).toEqual({});
  });

  it("does not settle a draw for an id that is not its own, whatever the type", async () => {
    const { page, settled } = await drawing();
    for (const id of ["1", 0, 2, -1, 1.5, NaN, Infinity, null, undefined, {}, [1], true, 2 ** 53, "__proto__", "constructor"]) {
      await page.say({ kind: "drawn", id, svg: "<svg/>" });
    }
    expect(settled).toEqual({});
    await page.say({ kind: "drawn", id: 1, svg: "<svg id='ok'/>" });
    expect(settled.svg).toBe("<svg id='ok'/>");
  });

  it("answers a draw once: a second answer for the same id changes nothing", async () => {
    const { page, settled } = await drawing();
    await page.say({ kind: "drawn", id: 1, svg: "<svg id='first'/>" });
    await page.say({ kind: "drawn", id: 1, svg: "<svg id='second'/>" });
    await page.say({ kind: "drawn", id: 1, error: "late" });
    expect(settled).toEqual({ svg: "<svg id='first'/>" });
  });

  it("fails a draw whose answer holds no text drawing, with a readable line", async () => {
    for (const svg of [undefined, null, 0, {}, [], true, ["<svg/>"], { toString: () => "<svg/>" }]) {
      const { page, settled } = await drawing();
      await page.say({ kind: "drawn", id: 1, svg });
      expect(settled.svg).toBeUndefined();
      expect(settled.error).toBe("The render frame answered no drawing.");
    }
  });

  it("says an error of the wrong type, blank or huge in one short line, never as an object", async () => {
    for (const error of [5, {}, [], null, "", "   \n", true, { message: "x" }]) {
      const { page, settled } = await drawing();
      await page.say({ kind: "drawn", id: 1, error });
      expect(settled.error).toBe("The render frame answered no drawing.");
    }
    const { page, settled } = await drawing();
    await page.say({ kind: "drawn", id: 1, error: `${BIDI}${"e".repeat(1_000_000)}` });
    expect(settled.error?.length).toBe(2000);
  });

  it("refuses a drawing over 2 MB, and keeps one at the limit as plain text", async () => {
    const big = await drawing();
    await big.page.say({ kind: "drawn", id: 1, svg: "s".repeat(MAX_FRAME_SVG + 1) });
    expect(big.settled.error).toBe("The drawing is over 2 MB.");
    const edge = await drawing();
    const svg = `<svg>${"<".repeat(MAX_FRAME_SVG - 11)}</svg>`;
    await edge.page.say({ kind: "drawn", id: 1, svg });
    expect(edge.settled.svg).toBe(svg);
  });

  it("keeps markup and script words as the text of the drawing: it is cleaned later, never run here", async () => {
    const { page, settled } = await drawing();
    const svg = `<svg onload="alert(1)"><script>alert(1)</script><a href="javascript:alert(1)">${BIDI}</a></svg>`;
    await page.say({ kind: "drawn", id: 1, svg });
    expect(settled.svg).toBe(svg);
  });

  it("stops and fails the draw for a frozen realm only when frozen is exactly true", async () => {
    for (const frozen of ["true", 1, {}, [], null, undefined]) {
      const page = fakePage();
      const result = page.host.draw(key, ask);
      await page.tick();
      await page.say({ kind: "ready", frozen });
      expect(page.sent[0]).toMatchObject({ kind: "load" });
      expect(page.removed()).toBe(0);
      await page.say({ kind: "failed", error: "stop" });
      await expect(result).rejects.toThrow("stop");
    }
    const page = fakePage();
    const result = page.host.draw(key, ask);
    await page.tick();
    await page.say({ kind: "ready", frozen: true });
    await expect(result).rejects.toThrow("frozen");
    expect(page.removed()).toBe(1);
  });

  it("words a failed load from an error that is not a string, and from a huge one", async () => {
    for (const error of [undefined, null, 7, {}, [], "  "]) {
      const page = fakePage();
      const result = page.host.draw(key, ask);
      await page.tick();
      await page.say({ kind: "ready", frozen: false });
      await page.say({ kind: "failed", error });
      await expect(result).rejects.toThrow("The render frame's module did not load: no reason given");
    }
    const page = fakePage();
    const result = page.host.draw(key, ask);
    await page.tick();
    await page.say({ kind: "ready", frozen: false });
    await page.say({ kind: "failed", error: "x".repeat(1_000_000) });
    await expect(result).rejects.toThrow(/did not load: x{2000}$/);
  });

  it("survives ten thousand junk messages and a flood of repeated ones, then still answers", async () => {
    const { page, settled } = await drawing();
    const started = performance.now();
    for (let i = 0; i < 10_000; i++) {
      await page.raw(i % 5 === 0 ? { papoteFrame: 1, kind: "drawn", id: i + 2, svg: "x" } : i % 5 === 1 ? { papoteFrame: 1, kind: "loaded" } : i % 5 === 2 ? { papoteFrame: 1, kind: "ready", frozen: false } : i % 5 === 3 ? `junk${i}` : null);
    }
    expect(performance.now() - started).toBeLessThan(10_000);
    expect(settled).toEqual({});
    await page.say({ kind: "drawn", id: 1, svg: "<svg/>" });
    expect(settled.svg).toBe("<svg/>");
  });

  it("hears nothing once stopped: a late answer to a stopped draw settles nothing twice", async () => {
    const { page, settled } = await drawing();
    await page.advance(FRAME_DRAW_MS);
    expect(settled.error).toBe("Drawing took longer than 10 s.");
    expect(page.removed()).toBe(1);
    await page.say({ kind: "drawn", id: 1, svg: "<svg/>" });
    expect(settled).toEqual({ error: "Drawing took longer than 10 s." });
    expect(page.pendingTimers()).toBe(0);
  });

  it("answers a message on the wrong kind with the same words as no message: nothing", async () => {
    const { page, settled } = await drawing();
    for (const kind of ["constructor", "__proto__", "toString", "DRAWN", "Drawn ", "draw", "load", "hasOwnProperty"]) {
      await page.say({ kind, id: 1, svg: "<svg/>", error: "x", frozen: true });
    }
    expect(settled).toEqual({});
    expect(page.removed()).toBe(0);
  });
});

describe("the window the messages come from", () => {
  const event = (over: Record<string, unknown>) => ({ origin: "null", source: null, data: {}, ...over }) as unknown as MessageEvent<unknown>;

  it("hears only the frame's own window from an opaque origin, never a page or a stranger", () => {
    const own = {};
    const heard: unknown[] = [];
    const listener = frameListener(() => own, (d) => { heard.push(d); });
    for (const origin of ["https://evil.test", "http://papote-frame.localhost", "", "NULL", "null "]) listener(event({ origin, source: own, data: "x" }));
    listener(event({ source: {}, data: "stranger" }));
    listener(event({ source: null, data: "no source" }));
    listener(event({ source: own, data: JSON.parse('{"__proto__":{"x":1}}') }));
    expect(heard).toHaveLength(1);
    expect(({} as Record<string, unknown>).x).toBeUndefined();
  });
});
