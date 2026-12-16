// Check now's flow (state/checkNow.ts): which sources the wait follows, when it is over, and the
// order of the steps: Papote only is Papote's check alone; Papote and plugins runs both, then
// offers Update all only when something is on offer and the plugins were checked. One check at a
// time, a refusal of the plugins' check being no failure.

import { createRoot } from "solid-js";
import { createStore } from "solid-js/store";
import { describe, expect, it, vi } from "vitest";
import { checkedByServer, checksBefore, checksEnded, createCheckNow, whenEnded, type CheckNowDeps } from "../src/state/checkNow";
import { MIN, NOW, source } from "./sourceFixtures";

vi.mock("../src/state/client", () => ({
  connection: { request: () => Promise.reject(new Error("no server")), onPluginSourcesChanged: () => () => undefined, onReady: () => () => undefined },
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));

/** A promise the test resolves itself. */
function deferred<T>() {
  let resolve: (v: T) => void = () => undefined;
  const promise = new Promise<T>((r) => { resolve = r; });
  return { promise, resolve };
}

const flush = () => new Promise((r) => setTimeout(r, 0));

function fakes(over: Partial<CheckNowDeps> = {}) {
  const log: string[] = [];
  const deps: CheckNowDeps = {
    checkPapote: () => { log.push("papote"); return Promise.resolve(); },
    checkPlugins: () => { log.push("plugins"); return Promise.resolve(true); },
    hasUpdates: () => true,
    offerUpdates: () => { log.push("offer"); },
    ...over,
  };
  return { log, deps };
}

describe("the sources the wait follows", () => {
  it("follows the enabled TUF sources the server checks, never a local folder, one off or not configured", () => {
    expect(checkedByServer(source("acme"))).toBe(true);
    expect(checkedByServer(source("dev", { kind: "local-folder" }))).toBe(false);
    expect(checkedByServer(source("off", { enabled: false, state: "off" }))).toBe(false);
    expect(checkedByServer(source("papote", { kind: "papote-catalogue", state: "not-configured" }))).toBe(false);
    expect(checkedByServer(source("far", { state: "unreachable" }))).toBe(true);
    expect([...checksBefore([source("acme"), source("dev", { kind: "local-folder" }), source("new", { lastChecked: null, state: "checking" })])]).toEqual([
      ["acme", NOW - 4 * MIN],
      ["new", null],
    ]);
  });

  it("is over once every source's last check moved, or it went away or off", () => {
    const before = checksBefore([source("acme"), source("bolt")]);
    expect(checksEnded(before, [source("acme"), source("bolt")])).toBe(false);
    expect(checksEnded(before, [source("acme", { lastChecked: NOW }), source("bolt")])).toBe(false);
    expect(checksEnded(before, [source("acme", { lastChecked: NOW }), source("bolt", { lastChecked: NOW, state: "unreachable" })])).toBe(true);
    expect(checksEnded(before, [source("acme", { lastChecked: NOW })])).toBe(true);
    expect(checksEnded(before, [source("acme", { lastChecked: NOW }), source("bolt", { enabled: false, state: "off" })])).toBe(true);
    expect(checksEnded(new Map(), [])).toBe(true);
  });

  it("waits for the store to say so, or for the timeout", async () => {
    const [store, set] = createStore({ done: false });
    let over = false;
    void whenEnded(() => store.done, 10_000).then(() => { over = true; });
    await flush();
    expect(over).toBe(false);
    set("done", true);
    await flush();
    expect(over).toBe(true);

    vi.useFakeTimers();
    try {
      let timedOut = false;
      void whenEnded(() => false, 5_000).then(() => { timedOut = true; });
      await vi.advanceTimersByTimeAsync(4_999);
      expect(timedOut).toBe(false);
      await vi.advanceTimersByTimeAsync(1);
      expect(timedOut).toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("createCheckNow", () => {
  it("Papote only checks Papote, and never offers an update", async () => {
    const { log, deps } = fakes();
    await createRoot(() => createCheckNow(deps)).run("papote");
    expect(log).toEqual(["papote"]);
  });

  it("Papote and plugins checks both, then offers Update all once both ended", async () => {
    const papote = deferred<undefined>();
    const plugins = deferred<boolean>();
    const { log, deps } = fakes({
      checkPapote: () => { log.push("papote"); return papote.promise; },
      checkPlugins: () => { log.push("plugins"); return plugins.promise; },
    });
    const c = createRoot(() => createCheckNow(deps));
    const run = c.run("papote-and-plugins");
    expect(log).toEqual(["papote", "plugins"]);
    expect(c.running()).toBe(true);
    papote.resolve(undefined);
    await flush();
    expect(log).not.toContain("offer");
    plugins.resolve(true);
    await run;
    expect(log).toEqual(["papote", "plugins", "offer"]);
    expect(c.running()).toBe(false);
  });

  it("offers nothing when nothing is new", async () => {
    const { log, deps } = fakes({ hasUpdates: () => false });
    await createRoot(() => createCheckNow(deps)).run("papote-and-plugins");
    expect(log).toEqual(["papote", "plugins"]);
  });

  it("falls back to Papote's check alone when the plugins' check is refused or fails, without throwing", async () => {
    for (const checkPlugins of [() => Promise.resolve(false), () => Promise.reject(new Error("feature disabled"))]) {
      const { log, deps } = fakes({ checkPlugins });
      const c = createRoot(() => createCheckNow(deps));
      await expect(c.run("papote-and-plugins")).resolves.toBeUndefined();
      expect(log).toEqual(["papote"]);
      expect(c.running()).toBe(false);
    }
  });

  it("keeps one check in flight: a second press while the plugins are checked starts nothing", async () => {
    const plugins = deferred<boolean>();
    const { log, deps } = fakes({ checkPlugins: () => { log.push("plugins"); return plugins.promise; } });
    const c = createRoot(() => createCheckNow(deps));
    const first = c.run("papote-and-plugins");
    await c.run("papote-and-plugins");
    await c.run("papote");
    expect(log).toEqual(["papote", "plugins"]);
    plugins.resolve(true);
    await first;
    expect(log).toEqual(["papote", "plugins", "offer"]);
  });

  it("still offers the plugins' updates when Papote's check failed, and is free again", async () => {
    const { log, deps } = fakes({ checkPapote: () => Promise.reject(new Error("boom")) });
    const c = createRoot(() => createCheckNow(deps));
    await expect(c.run("papote-and-plugins")).resolves.toBeUndefined();
    expect(log).toEqual(["plugins", "offer"]);
    expect(c.running()).toBe(false);
  });
});
