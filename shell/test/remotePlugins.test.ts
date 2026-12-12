// The sources' listing store: read on watch, again on `plugin.sourcesChanged`,
// `plugin.installedChanged` and after a reconnect; an older answer never over a newer one; a
// failure after a list was shown keeps the list and says so.

import type { PluginRemoteListResult } from "@bindings/PluginRemoteListResult";
import type { RemotePlugin } from "@bindings/RemotePlugin";
import { beforeEach, describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => {
  const calls: { method: string; params: unknown }[] = [];
  const answers: (() => Promise<unknown>)[] = [];
  const sources = new Set<() => void>();
  const installed = new Set<() => void>();
  const ready = new Set<() => void>();
  return {
    calls,
    answers,
    sources,
    installed,
    ready,
    connection: {
      request: (method: string, params: unknown) => {
        calls.push({ method, params });
        const next = answers.shift();
        return next ? next() : Promise.reject(new Error(`no answer for ${method}`));
      },
      onPluginSourcesChanged: (h: () => void) => { sources.add(h); return () => sources.delete(h); },
      onPluginInstalledChanged: (h: () => void) => { installed.add(h); return () => installed.delete(h); },
      onReady: (h: () => void) => { ready.add(h); return () => ready.delete(h); },
    },
  };
});

vi.mock("../src/state/client", () => ({
  connection: fake.connection,
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));

// Remote marketplace and Updates on (Settings › Experimental): this file tests the features themselves.
const { takeFlags } = await import("../src/state/experimental");
takeFlags({ remoteMarketplace: true, updates: true });
const { loadRemote, remoteState, watchRemote } = await import("../src/state/remotePlugins");

function plugin(id: string): RemotePlugin {
  return {
    id, version: "1.0.0", published: null, security: false, papote: null, compatible: true, source: "papote", offers: [],
    hasLogo: false, stale: false, localCopy: false, installed: null, name: id, description: null, category: null, publisher: null, keywords: [],
  };
}
const listed = (...ids: string[]): PluginRemoteListResult => ({ plugins: ids.map(plugin) });
const flush = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  fake.calls.length = 0;
  fake.answers.length = 0;
});

describe("remotePlugins", () => {
  it("reads on watch and again on each announced change and reconnect, until unwatched", async () => {
    fake.answers.push(() => Promise.resolve(listed("a")));
    const stop = watchRemote();
    await flush();
    expect(remoteState.load.status).toBe("ready");
    expect(remoteState.plugins.map((p) => p.id)).toEqual(["a"]);

    for (const [set, id] of [[fake.sources, "b"], [fake.installed, "c"], [fake.ready, "d"]] as const) {
      fake.answers.push(() => Promise.resolve(listed(id)));
      for (const h of set) h();
      await flush();
      expect(remoteState.plugins.map((p) => p.id)).toEqual([id]);
    }
    expect(fake.calls.every((c) => c.method === "plugin.remoteList")).toBe(true);

    stop();
    expect(fake.sources.size + fake.installed.size + fake.ready.size).toBe(0);
  });

  it("drops an older answer that comes after a newer one", async () => {
    let first: (v: unknown) => void = () => {};
    fake.answers.push(() => new Promise((r) => { first = r; }));
    fake.answers.push(() => Promise.resolve(listed("new")));
    const a = loadRemote();
    const b = loadRemote();
    await b;
    first(listed("old"));
    await a;
    expect(remoteState.plugins.map((p) => p.id)).toEqual(["new"]);
  });

  it("keeps the list shown when a later read fails, and says the read failed", async () => {
    fake.answers.push(() => Promise.resolve(listed("kept")));
    await loadRemote();
    fake.answers.push(() => Promise.reject(new Error("socket closed")));
    await loadRemote();
    expect(remoteState.plugins.map((p) => p.id)).toEqual(["kept"]);
    expect(remoteState.load).toEqual({ status: "error", message: "socket closed" });
  });
});
