// The boot digest (row 203 step 15, D21): `pluginNews()` tells nothing until the server says its
// start check ended (or the bounded wait for a server that never says it runs out), then one
// digest holds all the news; later news goes to the digest and its own notices, never twice.

import type { UpdateOffer } from "@bindings/UpdateOffer";
import { createRoot } from "solid-js";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => {
  const handlers = new Map<string, () => Promise<unknown>>();
  return {
    handlers,
    connection: {
      request: (method: string) => {
        const h = handlers.get(method);
        return h ? h() : Promise.reject(new Error(`no answer for ${method}`));
      },
      onPluginInstalledChanged: () => () => {},
      onPluginUpdatesChanged: () => () => {},
      onPluginSourcesChanged: () => () => {},
      onReady: () => () => {},
    },
  };
});

vi.mock("../src/state/client", () => ({
  connection: fake.connection,
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
  workspaces: { list: [] },
}));

// The names and the policy come from the sources and the listing, which are read once: answered here.
vi.mock("../src/state/pluginSources", () => ({
  loadSources: () => Promise.resolve(),
  sourcesState: { load: { status: "ready" }, updates: { policy: "ask" } },
}));
vi.mock("../src/state/remotePlugins", () => ({
  loadRemote: () => Promise.resolve(),
  remoteState: { load: { status: "ready" }, plugins: [{ id: "git", name: "Git" }, { id: "sec", name: "Security" }, { id: "new", name: "New" }] },
}));

const { takeFlags } = await import("../src/state/experimental");
takeFlags({ remoteMarketplace: true, updates: true });
const { loadUpdates, SETTLE_WAIT_MS } = await import("../src/state/pluginUpdates");
const { newsReady, pluginNews, resetPluginNews } = await import("../src/state/pluginUpdateNews");

const offer = (plugin: string, over: Partial<UpdateOffer> = {}): UpdateOffer => ({
  plugin, installed: "1.0.0", offered: "1.1.0", source: "acme", security: false, change: "minor", activeYanked: false, automatic: false, ...over,
});
const answer = (offers: UpdateOffer[], settled?: boolean) =>
  fake.handlers.set("plugin.updates", () => Promise.resolve({ offers, withdrawn: [], checkedAt: 1, ...(settled === undefined ? {} : { settled }) }));
const news = () => createRoot((dispose) => { const n = pluginNews(); dispose(); return n; });

describe("the boot digest", () => {
  beforeAll(() => { vi.useFakeTimers(); });
  afterAll(() => { vi.useRealTimers(); });

  it("waits for `settled`, then folds all the news into one digest; later news is told apart", async () => {
    resetPluginNews();
    answer([offer("git"), offer("sec", { security: true })], false);
    await loadUpdates();
    expect(newsReady()).toBe(false);
    expect(news()).toEqual({ digest: [], security: [], withdrawn: [] });

    answer([offer("git"), offer("sec", { security: true })], true);
    await loadUpdates();
    expect(newsReady()).toBe(true);
    const boot = news();
    expect(boot.digest.map((i) => i.plugin)).toEqual(["sec", "git"]);
    expect(boot.security).toEqual([]);

    // A later check: what the digest told is not told again; a new security fix is told on its own.
    answer([offer("git"), offer("sec", { security: true }), offer("new", { security: true })], true);
    await loadUpdates();
    const later = news();
    expect(later.digest).toEqual([]);
    expect(later.security.map((i) => i.plugin)).toEqual(["new"]);
  });

  it("speaks after the bounded wait when the server never says `settled`", async () => {
    resetPluginNews();
    answer([offer("git")]);
    await loadUpdates();
    expect(news().digest).toEqual([]);
    vi.advanceTimersByTime(SETTLE_WAIT_MS + 1);
    expect(news().digest.map((i) => i.plugin)).toEqual(["git"]);
  });
});
