// What the shell keeps of a plugin's files between mounts: view sources (state/plugins.ts) and
// images (state/pluginDetails.ts). A reconnection forgets both (the server may have restarted with
// a plugin changed on disk, and no `plugin.reloaded` says so); a late failure never evicts a newer
// entry; the images are kept most recent last, up to a cap, and forgotten per plugin.

import { createRoot } from "solid-js";
import { beforeEach, describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => {
  const ready = new Set<() => void>();
  const calls: { method: string; params: Record<string, unknown> }[] = [];
  let answer: (method: string, params: Record<string, unknown>) => Promise<unknown> = () => Promise.reject(new Error("no answer"));
  return {
    ready,
    calls,
    setAnswer: (fn: typeof answer) => { answer = fn; },
    connection: {
      request: (method: string, params: Record<string, unknown>) => {
        calls.push({ method, params });
        return answer(method, params);
      },
      onReady: (h: () => void) => { ready.add(h); return () => ready.delete(h); },
      onPluginEvent: () => () => undefined,
      onPluginReloaded: () => () => undefined,
    },
  };
});

vi.mock("../src/state/client", () => ({
  connection: fake.connection,
  messageOf: (error: unknown) => (error instanceof Error ? error.message : String(error)),
  useTopic: () => () => ({ status: "loading" }),
}));
vi.mock("../src/state/router", () => ({ navigate: () => undefined, currentSearch: () => "", route: () => ({ name: "home" }) }));
vi.mock("../src/state/toasts", () => ({ toasts: { pushView: () => undefined, endOwner: () => undefined } }));

const { viewDeps, forgetViews } = await import("../src/state/plugins");
const { forgetAssets, usePluginAsset } = await import("../src/state/pluginDetails");

const reconnect = () => { for (const h of fake.ready) h(); };
const flush = () => new Promise((r) => setTimeout(r, 0));
const of = (method: string) => fake.calls.filter((c) => c.method === method);
const PNG = { mime: "image/png", data: "iVBORw0KGgo=" };

beforeEach(() => {
  fake.calls.length = 0;
  fake.setAnswer((method) => Promise.resolve(method === "plugin.view" ? { source: "export default 1;" } : PNG));
});

/** Loads `plugin`'s image `path` through a component, and answers its state once settled. */
async function asset(plugin: string, path: string) {
  const r = createRoot((dispose) => ({ dispose, read: usePluginAsset(() => plugin, () => path) }));
  await flush();
  const state = r.read();
  r.dispose();
  return state;
}

describe("view sources", () => {
  it("are fetched once, and again after a reconnection", async () => {
    const load = viewDeps("dev", "dice", "views/tab.js", "shell.tab:dice").load;
    await load();
    await load();
    expect(of("plugin.view")).toHaveLength(1);
    reconnect();
    await load();
    expect(of("plugin.view")).toHaveLength(2);
  });

  it("keep a newer load when an older one fails after a reload", async () => {
    let fail: (e: unknown) => void = () => undefined;
    fake.setAnswer(() => new Promise((_, reject) => { fail = reject; }));
    const load = viewDeps("dev", "late", "views/tab.js", "shell.tab:late").load;
    const old = load();
    forgetViews("dev", "late");
    fake.setAnswer(() => Promise.resolve({ source: "new" }));
    expect(await load()).toBe("new");
    fail(new Error("lost"));
    await old.catch(() => undefined);
    await flush();
    expect(await load()).toBe("new");
    expect(of("plugin.view")).toHaveLength(2);
  });
});

describe("plugin images", () => {
  it("are fetched once, and again after a reconnection or a forget", async () => {
    expect(await asset("dice", "logo.png")).toEqual({ status: "ready", url: `data:image/png;base64,${PNG.data}` });
    await asset("dice", "logo.png");
    expect(of("plugin.asset")).toHaveLength(1);
    reconnect();
    await asset("dice", "logo.png");
    expect(of("plugin.asset")).toHaveLength(2);
    forgetAssets("dice");
    await asset("dice", "logo.png");
    expect(of("plugin.asset")).toHaveLength(3);
  });

  it("keep no failure, and evict the least recently used past 48", async () => {
    fake.setAnswer(() => Promise.reject(new Error("offline")));
    expect(await asset("lru", "fail.png")).toEqual({ status: "failed" });
    fake.setAnswer(() => Promise.resolve(PNG));
    expect(await asset("lru", "fail.png")).toMatchObject({ status: "ready" });
    reconnect();
    fake.calls.length = 0;
    for (let i = 0; i < 49; i += 1) await asset("lru", `${i}.png`);
    await asset("lru", "48.png");
    expect(of("plugin.asset")).toHaveLength(49);
    // The first one asked is the one gone.
    await asset("lru", "0.png");
    expect(of("plugin.asset")).toHaveLength(50);
  });
});
