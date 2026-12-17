// Check now over every plugin source (state/checkNow.ts's checkPluginSources), over a fake
// server: `plugin.sourceCheck` answers at once, each source's end is a `plugin.sourcesChanged`
// that moves its `lastChecked`; the offers are read again once all ended. A refusal (plugin
// updates off) is no failure: no plugin was checked.

import type { PluginSourcesResult } from "@bindings/PluginSourcesResult";
import type { SourceView } from "@bindings/SourceView";
import { afterEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { NOW, source } from "./sourceFixtures";

const fake = vi.hoisted(() => {
  const calls: string[] = [];
  const changed = new Set<() => void>();
  const server = {
    sources: [] as unknown[],
    refuseCheck: false,
  };
  return {
    calls,
    changed,
    server,
    connection: {
      request: (method: string) => {
        calls.push(method);
        if (method === "plugin.sources") return Promise.resolve({ sources: server.sources, updates: { policy: "ask", checkAtStart: true, checkDaily: true } });
        if (method === "plugin.sourceCheck") {
          return server.refuseCheck ? Promise.reject(new Error("refused")) : Promise.resolve({});
        }
        if (method === "plugin.updates") return Promise.resolve({ offers: [], withdrawn: [], checkedAt: null, settled: true });
        return Promise.reject(new Error(`no answer for ${method}`));
      },
      onPluginSourcesChanged: (h: () => void) => { changed.add(h); return () => changed.delete(h); },
      onPluginUpdatesChanged: () => () => undefined,
      onReady: () => () => undefined,
    },
  };
});

vi.mock("../src/state/client", () => ({
  connection: fake.connection,
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));

const { takeFlags } = await import("../src/state/experimental");
takeFlags({ remoteMarketplace: true, updates: true });
const { checkPluginSources } = await import("../src/state/checkNow");

const flush = () => new Promise((r) => setTimeout(r, 0));

/** The server's sources change: every window is told. */
function sourcesNow(sources: SourceView[]) {
  const listed: PluginSourcesResult["sources"] = sources;
  fake.server.sources = listed;
  for (const h of fake.changed) h();
}

afterEach(() => {
  fake.calls.length = 0;
  fake.server.refuseCheck = false;
});

describe("checkPluginSources", () => {
  it("waits for every source's check to end, then reads the offers, and stops listening", async () => {
    fake.server.sources = [source("acme"), source("bolt"), source("dev", { kind: "local-folder" })];
    let done: boolean | null = null;
    void checkPluginSources(10_000).then((r) => { done = r; });
    await flush();
    expect(fake.calls).toContain("plugin.sourceCheck");
    expect(done).toBeNull();

    sourcesNow([source("acme", { lastChecked: NOW }), source("bolt"), source("dev", { kind: "local-folder" })]);
    await flush();
    expect(done).toBeNull();
    expect(fake.calls).not.toContain("plugin.updates");

    // The local folder is never checked: the wait does not hold for it.
    sourcesNow([source("acme", { lastChecked: NOW }), source("bolt", { lastChecked: NOW, state: "unreachable" }), source("dev", { kind: "local-folder" })]);
    await flush();
    await flush();
    expect(done).toBe(true);
    expect(fake.calls.at(-1)).toBe("plugin.updates");
    expect(fake.changed.size).toBe(0);
  });

  it("answers false, quietly, when the server refuses the check", async () => {
    fake.server.sources = [source("acme")];
    fake.server.refuseCheck = true;
    await expect(checkPluginSources(10_000)).resolves.toBe(false);
    expect(fake.calls).not.toContain("plugin.updates");
    expect(fake.changed.size).toBe(0);
  });

  it("answers false when Check now over every source is off (feature disabled)", async () => {
    fake.server.sources = [source("acme")];
    const request = fake.connection.request;
    fake.connection.request = (method: string) =>
      method === "plugin.sourceCheck" ? Promise.reject(new RpcFailure({ code: codes.featureDisabled, message: "off" })) : request(method);
    try {
      await expect(checkPluginSources(10_000)).resolves.toBe(false);
    } finally {
      fake.connection.request = request;
    }
  });

  it("gives up waiting after the timeout, the offers read all the same", async () => {
    fake.server.sources = [source("acme")];
    vi.useFakeTimers();
    try {
      let done: boolean | null = null;
      void checkPluginSources(1_000).then((r) => { done = r; });
      await vi.advanceTimersByTimeAsync(999);
      expect(done).toBeNull();
      await vi.advanceTimersByTimeAsync(1);
      expect(done).toBe(true);
      expect(fake.calls.at(-1)).toBe("plugin.updates");
    } finally {
      vi.useRealTimers();
    }
  });
});
