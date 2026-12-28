// `shell.fence` and render frames (wiki: Diagrams plugin): which plugin draws a fence language,
// and the frame host's protocol, limits and stops, with a fake frame and fake timers: a start that
// fails fails the draws waiting on it at once, and a draw asked later starts the frame again. The
// frame itself (crates/papote-app/src/frame_protocol.rs) is checked in the app.

import type { PluginGrant } from "@bindings/PluginGrant";
import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { describe, expect, it, vi } from "vitest";
import { fenceOwners } from "../src/plugins/fences";
import { FRAME_DRAW_MS, FRAME_IDLE_MS, FRAME_START_MS, FrameError, FrameHost, MAX_FENCE_SOURCE, OPAQUE_ORIGIN, frameListener, frameUrl, type FrameDeps } from "../src/plugins/frameHost";

function grant(id: string, addedAt: number): PluginGrant {
  return { plugin: id, version: "0.1.0", permissions: {} as PluginGrant["permissions"], programPaths: {},
    programChecks: [], backend: "wasm", componentSha256: null, addedAt, allowedTools: [], power: false };
}

function plugin(id: string, addedAt: number, over: Partial<PluginView> = {}): PluginView {
  return {
    id, name: id, version: "0.1.0", description: "", added: grant(id, addedAt), state: "running", keepAlive: false, error: null,
    keywords: [], warnings: [], unusableHere: [], requiredBy: [], tabs: [], status: [], cards: [], panes: [],
    commands: [], menus: [], viewers: [], search: [], links: [], slotViews: [], workspaceHas: {}, settings: null, host: [], ui: null, frames: {}, ...over,
  };
}
const snapshot = (...plugins: PluginView[]): PluginsSnapshot => ({ plugins: Object.fromEntries(plugins.map((p) => [p.id, p])) });
const fence = (id: string, langs: string[], priority = 0) => ({ id, langs, frame: `dist/${id}.js`, priority });

describe("fenceOwners", () => {
  it("gives each language to the highest priority, then the first plugin added", () => {
    const owners = fenceOwners(snapshot(
      plugin("later", 2, { fences: [fence("m2", ["mermaid"])] }),
      plugin("diagrams", 1, { fences: [fence("mermaid", ["mermaid"]), fence("salt", ["salt"])] }),
      plugin("graphs", 3, { fences: [fence("dot", ["dot", "salt"], 5)] }),
    ));
    expect(owners.get("mermaid")?.key).toBe("diagrams.mermaid");
    expect(owners.get("salt")?.key).toBe("graphs.dot");
    expect(owners.get("dot")?.fence.frame).toBe("dist/dot.js");
  });

  it("skips failed, not added and fence-less plugins", () => {
    const owners = fenceOwners(snapshot(
      plugin("broken", 1, { state: "failed", fences: [fence("a", ["a"])] }),
      plugin("absent", 1, { added: null, fences: [fence("b", ["b"])] }),
      plugin("old", 1),
    ));
    expect(owners.size).toBe(0);
    expect(fenceOwners(undefined).size).toBe(0);
  });
});

describe("frameUrl", () => {
  it("names the scheme as each platform's webview does", () => {
    expect(frameUrl("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Edg/131")).toBe("http://papote-frame.localhost/");
    expect(frameUrl("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)")).toBe("papote-frame://localhost/");
  });
});

/** A fake page: one frame at a time, its messages recorded, timers run by hand. */
function fakePage(module: Promise<string> = Promise.resolve("export function draw() {}")) {
  const sent: Record<string, unknown>[] = [];
  let hear: ((data: unknown) => void) | null = null;
  let mounted = 0;
  let removed = 0;
  let now = 0;
  const timers = new Map<number, { at: number; run: () => void }>();
  let nextTimer = 0;
  const deps: FrameDeps = {
    load: () => module,
    mount: (_url, onMessage) => {
      mounted += 1;
      hear = onMessage;
      return { post: (m) => { sent.push(m as Record<string, unknown>); }, remove: () => { removed += 1; hear = null; } };
    },
    setTimeout: (run, ms) => { timers.set(++nextTimer, { at: now + ms, run }); return nextTimer; },
    clearTimeout: (h) => { timers.delete(h as number); },
  };
  const tick = async () => { for (let i = 0; i < 5; i++) await Promise.resolve(); };
  return {
    host: new FrameHost(deps, "papote-frame://localhost/"),
    sent,
    say: async (m: Record<string, unknown>) => { hear?.({ papoteFrame: 1, ...m }); await tick(); },
    raw: async (m: unknown) => { hear?.(m); await tick(); },
    advance: async (ms: number) => {
      now += ms;
      for (const [id, t] of [...timers]) if (t.at <= now) { timers.delete(id); t.run(); }
      await tick();
    },
    tick,
    counts: () => ({ mounted, removed }),
  };
}

const key = { workspace: "dev", plugin: "diagrams", frame: "dist/draw.js" };
const ask = { lang: "mermaid", source: "graph TD; A-->B", theme: { dark: false } };

describe("FrameHost", () => {
  it("starts the frame, loads the module, draws, and reuses the frame", async () => {
    const page = fakePage();
    const first = page.host.draw(key, ask);
    await page.tick();
    await page.say({ kind: "ready", frozen: false });
    expect(page.sent[0]).toMatchObject({ papoteFrame: 1, kind: "load", source: "export function draw() {}" });
    await page.say({ kind: "loaded" });
    expect(page.sent[1]).toMatchObject({ kind: "draw", id: 1, lang: "mermaid", source: ask.source });
    await page.say({ kind: "drawn", id: 1, svg: "<svg/>" });
    await expect(first).resolves.toBe("<svg/>");
    const second = page.host.draw(key, { ...ask, source: "graph LR; X" });
    await page.tick();
    expect(page.sent[2]).toMatchObject({ kind: "draw", id: 2 });
    await page.say({ kind: "drawn", id: 2, error: "Parse error on line 1" });
    await expect(second).rejects.toThrow("Parse error on line 1");
    expect(page.counts().mounted).toBe(1);
  });

  it("draws one block at a time, in order", async () => {
    const page = fakePage();
    const a = page.host.draw(key, { ...ask, source: "a" });
    const b = page.host.draw(key, { ...ask, source: "b" });
    await page.tick();
    await page.say({ kind: "ready", frozen: false });
    await page.say({ kind: "loaded" });
    expect(page.sent.filter((m) => m.kind === "draw").map((m) => m.source)).toEqual(["a"]);
    await page.say({ kind: "drawn", id: 1, svg: "<svg id='a'/>" });
    await page.tick();
    expect(page.sent.filter((m) => m.kind === "draw").map((m) => m.source)).toEqual(["a", "b"]);
    await page.say({ kind: "drawn", id: 2, svg: "<svg id='b'/>" });
    await expect(Promise.all([a, b])).resolves.toEqual(["<svg id='a'/>", "<svg id='b'/>"]);
  });

  it("refuses a frozen realm, a module that does not load, and ignores stray messages", async () => {
    const frozen = fakePage();
    const p = frozen.host.draw(key, ask);
    await frozen.tick();
    await frozen.say({ kind: "ready", frozen: true });
    await expect(p).rejects.toThrow("frozen");
    expect(frozen.counts().removed).toBe(1);

    const bad = fakePage();
    const q = bad.host.draw(key, ask);
    await bad.tick();
    await bad.raw({ kind: "loaded" });
    await bad.raw("loaded");
    await bad.say({ kind: "ready", frozen: false });
    await bad.say({ kind: "failed", error: "SyntaxError: Unexpected token" });
    await expect(q).rejects.toThrow("SyntaxError");
  });

  it("stops a frame that does not start, or overruns a draw, and starts a new one next time", async () => {
    const page = fakePage();
    const p = page.host.draw(key, ask);
    await page.tick();
    await page.advance(FRAME_START_MS);
    await expect(p).rejects.toThrow("did not start");
    const q = page.host.draw(key, ask);
    await page.tick();
    expect(page.counts().mounted).toBe(2);
    await page.say({ kind: "ready", frozen: false });
    await page.say({ kind: "loaded" });
    await page.advance(FRAME_DRAW_MS);
    await expect(q).rejects.toThrow("longer than 10 s");
    expect(page.counts().removed).toBe(2);
  });

  /** Why `draw` failed; null when it was drawn. Waits for the draw itself, never for a number of ticks. */
  const failureOf = (draw: Promise<string>): Promise<unknown> => draw.then(() => null, (error: unknown) => error);
  const drawsSent = (page: ReturnType<typeof fakePage>) => page.sent.filter((m) => m.kind === "draw").map((m) => m.source);

  it("fails every draw that waited on a start at once when it fails", async () => {
    const page = fakePage();
    const waiting = ["a", "b", "c"].map((source) => page.host.draw(key, { ...ask, source }));
    await page.tick();
    expect(page.counts().mounted).toBe(1);
    // One start's time, not three: were each draw to start the frame again, this would wait for ever.
    await page.advance(FRAME_START_MS);
    const failures = await Promise.all(waiting.map(failureOf));
    expect(page.counts()).toEqual({ mounted: 1, removed: 1 });
    for (const error of failures) {
      expect(error).toBeInstanceOf(FrameError);
      expect(error).toMatchObject({ kind: "start" });
      expect(error).toBe(failures[0]);
    }
  });

  it("fails the waiting draws with a module that does not load, and with a stop during the start", async () => {
    const bad = fakePage();
    const a = bad.host.draw(key, ask);
    const b = bad.host.draw(key, ask);
    await bad.tick();
    await bad.say({ kind: "ready", frozen: false });
    await bad.say({ kind: "failed", error: "SyntaxError: Unexpected token" });
    await expect(a).rejects.toThrow("SyntaxError");
    await expect(b).rejects.toThrow("SyntaxError");
    expect(bad.counts().mounted).toBe(1);

    const stopped = fakePage();
    const c = stopped.host.draw(key, ask);
    const d = stopped.host.draw(key, ask);
    await stopped.tick();
    stopped.host.stopPlugin("diagrams");
    expect(await failureOf(c)).toMatchObject({ kind: "stopped" });
    expect(await failureOf(d)).toMatchObject({ kind: "stopped" });
    expect(stopped.counts().mounted).toBe(1);
  });

  it("starts a new frame for a draw queued behind one that overran", async () => {
    const page = fakePage();
    const slow = page.host.draw(key, { ...ask, source: "slow" });
    const next = page.host.draw(key, { ...ask, source: "next" });
    await page.tick();
    await page.say({ kind: "ready", frozen: false });
    await page.say({ kind: "loaded" });
    await vi.waitFor(() => { expect(drawsSent(page)).toEqual(["slow"]); });
    await page.advance(FRAME_DRAW_MS);
    expect(await failureOf(slow)).toMatchObject({ kind: "slow" });
    // The frame was stopped by the overrun, not by a failed start: the queued draw starts another.
    await vi.waitFor(() => { expect(page.counts()).toEqual({ mounted: 2, removed: 1 }); });
    await page.say({ kind: "ready", frozen: false });
    await page.say({ kind: "loaded" });
    await vi.waitFor(() => { expect(drawsSent(page)).toEqual(["slow", "next"]); });
    await page.say({ kind: "drawn", id: 2, svg: "<svg id='next'/>" });
    await expect(next).resolves.toBe("<svg id='next'/>");
  });

  it("fails only the draws asked before a second start failed, each start once", async () => {
    const page = fakePage();
    const first = page.host.draw(key, ask);
    await page.tick();
    await page.advance(FRAME_START_MS);
    await expect(first).rejects.toThrow("did not start");
    const second = page.host.draw(key, ask);
    const third = page.host.draw(key, ask);
    await page.tick();
    await page.advance(FRAME_START_MS);
    await expect(second).rejects.toThrow("did not start");
    await expect(third).rejects.toThrow("did not start");
    expect(page.counts()).toEqual({ mounted: 2, removed: 2 });
  });

  it("caps the block and the drawing, and stops an idle frame", async () => {
    const page = fakePage();
    await expect(page.host.draw(key, { ...ask, source: "x".repeat(MAX_FENCE_SOURCE + 1) })).rejects.toThrow("256 KiB");
    const p = page.host.draw(key, ask);
    await page.tick();
    await page.say({ kind: "ready", frozen: false });
    await page.say({ kind: "loaded" });
    await page.say({ kind: "drawn", id: 1, svg: "x".repeat(2_000_001) });
    await expect(p).rejects.toThrow("over 2 MB");
    await page.advance(FRAME_IDLE_MS);
    expect(page.counts().removed).toBe(1);
  });

  it("stops a plugin's frames when it is reloaded", async () => {
    const page = fakePage();
    const p = page.host.draw(key, ask);
    await page.tick();
    page.host.stopPlugin("other");
    expect(page.counts().removed).toBe(0);
    page.host.stopPlugin("diagrams", "dev");
    await expect(p).rejects.toThrow("stopped");
    expect(page.counts().removed).toBe(1);
  });
});

describe("frameListener", () => {
  // Stand-ins for windows: the listener compares them by identity only.
  const own = { name: "the render frame" };
  const foreign = { name: "another frame" };
  const event = (source: unknown, origin: string, data: unknown = { papoteFrame: 1, kind: "ready" }) =>
    ({ source, origin, data }) as unknown as MessageEvent<unknown>;

  function listen(frame: () => unknown = () => own) {
    const heard: unknown[] = [];
    return { heard, on: frameListener(frame, (data) => { heard.push(data); }) };
  }

  it("hears the frame's own window, from its opaque origin", () => {
    const { heard, on } = listen();
    on(event(own, OPAQUE_ORIGIN, "hello"));
    expect(heard).toEqual(["hello"]);
  });

  it("ignores another window, even one with the same opaque origin", () => {
    const { heard, on } = listen();
    on(event(foreign, OPAQUE_ORIGIN));
    on(event(null, OPAQUE_ORIGIN));
    expect(heard).toEqual([]);
  });

  it("ignores the frame's window when the origin is not opaque", () => {
    const { heard, on } = listen();
    on(event(own, "https://evil.example"));
    on(event(own, "http://papote-frame.localhost"));
    on(event(own, ""));
    expect(heard).toEqual([]);
  });

  it("hears nothing while the frame has no window", () => {
    const gone = listen(() => null);
    gone.on(event(null, OPAQUE_ORIGIN));
    gone.on(event(foreign, OPAQUE_ORIGIN));
    expect(gone.heard).toEqual([]);
    const unset = listen(() => undefined);
    unset.on(event(undefined, OPAQUE_ORIGIN));
    expect(unset.heard).toEqual([]);
  });
});
