// Settings › Experimental (the flags Remote marketplace and Updates): the wire (the flags object,
// `experimental.changed`, the `-32008` refusal), the flags' store (read, set, a refused set kept on
// its row, an older answer never over a newer one, the handlers told only of a change), the gates of
// the stores they hide (nothing asked while off, `-32008` read as off rather than an error) and the
// category's place in the list.

import type { ExperimentalFlags } from "@bindings/ExperimentalFlags";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { parseIncoming } from "../src/api/incomingWire";

const fake = vi.hoisted(() => {
  const calls: { method: string; params: unknown }[] = [];
  const handlers = new Map<string, (params: unknown) => Promise<unknown>>();
  const changed = new Set<(flags: unknown) => void>();
  const ready = new Set<() => void>();
  return {
    calls,
    handlers,
    changed,
    ready,
    connection: {
      request: (method: string, params: unknown) => {
        calls.push({ method, params });
        const h = handlers.get(method);
        return h ? h(params) : Promise.reject(new Error(`no answer for ${method}`));
      },
      onExperimentalChanged: (h: (flags: unknown) => void) => { changed.add(h); return () => changed.delete(h); },
      onReady: (h: () => void) => { ready.add(h); return () => ready.delete(h); },
      onPluginSourcesChanged: () => () => {},
      onPluginInstalledChanged: () => () => {},
      onPluginUpdatesChanged: () => () => {},
    },
  };
});

vi.mock("../src/state/client", () => ({
  connection: fake.connection,
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));

const { EXPERIMENTAL_FLAGS, experimentalFlagsOf, featureDisabledOf } = await import("../src/api/experimentalWire");
const xp = await import("../src/state/experimental");
const { experimental, takeFlags, loadFlags, setFlag, noteDisabled, onFlagsChanged, changedFlags, pluginUpdatesAllowed, startExperimental } = xp;
const { loadSources, sourcesState } = await import("../src/state/pluginSources");
const { loadRemote, remoteState } = await import("../src/state/remotePlugins");
const { loadUpdates, pluginUpdates } = await import("../src/state/pluginUpdates");
const { aroundLink, xp: words } = await import("../src/state/experimentalStrings");
const { SETTINGS_CATEGORY_IDS, firstPage, pageIdOf, visiblePages } = await import("../src/state/settingsCategories");

const ON: ExperimentalFlags = { remoteMarketplace: true, updates: true };
const OFF: ExperimentalFlags = { remoteMarketplace: false, updates: false };
const disabled = (flag: string) => new RpcFailure({ code: codes.featureDisabled, message: "off", data: { flag } });
const flush = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  fake.calls.length = 0;
  fake.handlers.clear();
  takeFlags(OFF);
});

describe("the wire", () => {
  it("reads the flags object only when each flag is a boolean", () => {
    expect(experimentalFlagsOf({ remoteMarketplace: true, updates: false })).toEqual({ remoteMarketplace: true, updates: false });
    expect(experimentalFlagsOf({ remoteMarketplace: true, updates: false, extra: 1 })).toEqual({ remoteMarketplace: true, updates: false });
    expect(experimentalFlagsOf({ remoteMarketplace: "yes", updates: false })).toBeNull();
    expect(experimentalFlagsOf({ remoteMarketplace: true })).toBeNull();
    expect(experimentalFlagsOf(null)).toBeNull();
  });

  it("reads mcpServers when the server sends it, and leaves it out when it does not", () => {
    expect(experimentalFlagsOf({ remoteMarketplace: false, updates: true, mcpServers: true })).toEqual({ remoteMarketplace: false, updates: true, mcpServers: true });
    expect(experimentalFlagsOf({ remoteMarketplace: false, updates: true, experimentalPlugins: false, mcpServers: false })).toEqual({
      remoteMarketplace: false, updates: true, experimentalPlugins: false, mcpServers: false,
    });
    expect(experimentalFlagsOf({ remoteMarketplace: false, updates: true })).not.toHaveProperty("mcpServers");
    expect(experimentalFlagsOf({ remoteMarketplace: false, updates: true, mcpServers: "yes" })).toBeNull();
    expect(experimentalFlagsOf({ remoteMarketplace: false, updates: true, mcpServers: null })).toBeNull();
    const text = JSON.stringify({ jsonrpc: "2.0", method: "experimental.changed", params: { remoteMarketplace: false, updates: true, mcpServers: true } });
    expect(parseIncoming(text)).toEqual({ kind: "experimental-changed", flags: { remoteMarketplace: false, updates: true, mcpServers: true } });
  });

  it("parses experimental.changed, and drops a malformed one", () => {
    const text = (params: unknown) => JSON.stringify({ jsonrpc: "2.0", method: "experimental.changed", params });
    expect(parseIncoming(text(ON))).toEqual({ kind: "experimental-changed", flags: ON });
    expect(parseIncoming(text({ remoteMarketplace: 1, updates: true }))).toBeNull();
  });

  it("names the flag of a -32008 refusal, and nothing for any other error", () => {
    expect(codes.featureDisabled).toBe(-32008);
    expect(featureDisabledOf(disabled("remoteMarketplace"))).toBe("remoteMarketplace");
    expect(featureDisabledOf(disabled("updates"))).toBe("updates");
    expect(featureDisabledOf(disabled("teleport"))).toBeNull();
    expect(featureDisabledOf(new RpcFailure({ code: codes.conflict, message: "x", data: { flag: "updates" } }))).toBeNull();
    expect(featureDisabledOf(new Error("x"))).toBeNull();
    expect(featureDisabledOf(disabled("mcpServers"))).toBe("mcpServers");
    expect(featureDisabledOf(disabled("connectedAccounts"))).toBe("connectedAccounts");
    expect(EXPERIMENTAL_FLAGS).toEqual(["remoteMarketplace", "updates", "experimentalPlugins", "mcpServers", "connectedAccounts", "remoteBackend"]);
    expect(experimentalFlagsOf({ remoteMarketplace: false, updates: true, remoteBackend: true })?.remoteBackend).toBe(true);
    expect(experimentalFlagsOf({ remoteMarketplace: false, updates: true, remoteBackend: "yes" })).toBeNull();
    expect(experimentalFlagsOf({ remoteMarketplace: false, updates: true })).toEqual({ remoteMarketplace: false, updates: true });
  });

  it("reads connectedAccounts when the server sends it, and leaves it out when it does not", () => {
    expect(experimentalFlagsOf({ remoteMarketplace: false, updates: true, connectedAccounts: true })).toEqual({ remoteMarketplace: false, updates: true, connectedAccounts: true });
    expect(experimentalFlagsOf({ remoteMarketplace: false, updates: true })).not.toHaveProperty("connectedAccounts");
    expect(experimentalFlagsOf({ remoteMarketplace: false, updates: true, connectedAccounts: 1 })).toBeNull();
  });
});

describe("the flags' store", () => {
  it("knows which flags changed, and that plugin updates need only Updates", () => {
    expect(changedFlags(OFF, ON)).toEqual(["remoteMarketplace", "updates"]);
    expect(changedFlags(ON, { ...ON, mcpServers: true })).toEqual(["mcpServers"]);
    // Absent and off are the same: an older server's answer changes nothing.
    expect(changedFlags(ON, { ...ON, mcpServers: false })).toEqual([]);
    expect(changedFlags(ON, { remoteMarketplace: true, updates: false })).toEqual(["updates"]);
    expect(changedFlags(ON, ON)).toEqual([]);
    expect(pluginUpdatesAllowed(ON)).toBe(true);
    expect(pluginUpdatesAllowed({ remoteMarketplace: true, updates: false })).toBe(false);
    // Updates alone: plugin updates do not need the remote marketplace.
    expect(pluginUpdatesAllowed({ remoteMarketplace: false, updates: true })).toBe(true);
  });

  it("tells its handlers of a change only, with which flags changed", () => {
    const seen: string[][] = [];
    const stop = onFlagsChanged((_, changed) => seen.push([...changed]));
    takeFlags(OFF);
    takeFlags({ remoteMarketplace: true, updates: false });
    takeFlags({ remoteMarketplace: true, updates: false });
    stop();
    takeFlags(ON);
    expect(seen).toEqual([["remoteMarketplace"]]);
  });

  it("reads the flags at start, on experimental.changed and after a reconnect", async () => {
    fake.handlers.set("experimental.get", () => Promise.resolve(ON));
    startExperimental();
    for (const h of fake.ready) h();
    await flush();
    expect(fake.calls.map((c) => c.method)).toEqual(["experimental.get"]);
    expect(experimental.flags).toEqual(ON);
    expect(experimental.load.status).toBe("ready");
    for (const h of fake.changed) h({ remoteMarketplace: false, updates: true });
    expect(experimental.flags).toEqual({ remoteMarketplace: false, updates: true });
  });

  it("never lets an older read replace a newer one", async () => {
    let first: (v: unknown) => void = () => {};
    fake.handlers.set("experimental.get", () => new Promise((r) => { first = r; }));
    const older = loadFlags();
    fake.handlers.set("experimental.get", () => Promise.resolve(ON));
    await loadFlags();
    first(OFF);
    await older;
    expect(experimental.flags).toEqual(ON);
  });

  it("sets a flag and keeps what the server answers", async () => {
    fake.handlers.set("experimental.set", () => Promise.resolve({ remoteMarketplace: true, updates: false }));
    await setFlag("remoteMarketplace", true);
    expect(fake.calls).toEqual([{ method: "experimental.set", params: { flag: "remoteMarketplace", enabled: true } }]);
    expect(experimental.flags.remoteMarketplace).toBe(true);
    expect(experimental.errors.remoteMarketplace).toBeUndefined();
    expect(experimental.saving.remoteMarketplace).toBe(false);
  });

  it("leaves the flag as it was when the set is refused, its words on its row", async () => {
    fake.handlers.set("experimental.set", () => Promise.reject(new Error("disk full")));
    await setFlag("updates", true);
    expect(experimental.flags.updates).toBe(false);
    expect(experimental.errors.updates).toBe("disk full");
    expect(words("set.failedOn", { name: "Updates", message: "disk full" })).toBe("Updates could not be turned on: disk full");
  });

  it("takes a -32008 refusal as its flag off", () => {
    takeFlags(ON);
    expect(noteDisabled(new Error("other"))).toBe(false);
    expect(noteDisabled(disabled("remoteMarketplace"))).toBe(true);
    expect(experimental.flags).toEqual({ remoteMarketplace: false, updates: true });
  });
});

describe("the gated stores", () => {
  it("keeps the sources on this computer while Remote marketplace is off, and asks for nothing more with Updates off too", async () => {
    takeFlags({ remoteMarketplace: false, updates: false });
    fake.handlers.set("plugin.sources", () => Promise.resolve({
      sources: [{ id: "l1", kind: "local-folder" }, { id: "r1", kind: "offline-export" }, { id: "n1", kind: "company-copy" }],
      updates: { policy: "notify" },
    }));
    fake.handlers.set("plugin.remoteList", () => Promise.resolve({ plugins: [{ id: "p1", source: "r1" }] }));
    await Promise.all([loadSources(), loadRemote(), loadUpdates()]);
    expect(fake.calls.map((c) => c.method)).toEqual(["plugin.sources", "plugin.remoteList"]);
    expect(sourcesState.load.status).toBe("ready");
    expect(sourcesState.sources.map((s) => s.id)).toEqual(["l1", "r1"]);
    expect(sourcesState.updates).toBeNull();
    expect(remoteState.plugins.map((p) => p.id)).toEqual(["p1"]);
    expect(pluginUpdates.offers).toEqual([]);
    expect(pluginUpdates.load.status).toBe("ready");
  });

  it("asks for plugin updates and keeps their settings with Updates on, Remote marketplace off", async () => {
    takeFlags({ remoteMarketplace: false, updates: true });
    fake.handlers.set("plugin.sources", () => Promise.resolve({
      sources: [{ id: "l1", kind: "local-folder" }, { id: "n1", kind: "company-copy" }],
      updates: { policy: "notify" },
    }));
    fake.handlers.set("plugin.updates", () => Promise.resolve({ offers: [], withdrawn: [], checkedAt: null }));
    await Promise.all([loadSources(), loadUpdates()]);
    expect(fake.calls.map((c) => c.method).sort()).toEqual(["plugin.sources", "plugin.updates"]);
    // The listing stays behind Remote marketplace: only the sources on this computer are listed.
    expect(sourcesState.sources.map((s) => s.id)).toEqual(["l1"]);
    expect(sourcesState.updates).toEqual({ policy: "notify" });
  });

  it("asks for plugin updates only when Updates is on", async () => {
    takeFlags({ remoteMarketplace: true, updates: false });
    await loadUpdates();
    expect(fake.calls).toEqual([]);
    takeFlags(ON);
    fake.handlers.set("plugin.updates", () => Promise.resolve({ offers: [], withdrawn: [], checkedAt: null }));
    await loadUpdates();
    expect(fake.calls.map((c) => c.method)).toEqual(["plugin.updates"]);
  });

  it("reads a -32008 as off: the list is empty, not failed", async () => {
    takeFlags(ON);
    fake.handlers.set("plugin.sources", () => Promise.reject(disabled("remoteMarketplace")));
    fake.handlers.set("plugin.remoteList", () => Promise.reject(disabled("remoteMarketplace")));
    await loadSources();
    await loadRemote();
    expect(sourcesState.load.status).toBe("ready");
    expect(remoteState.load.status).toBe("ready");
    expect(experimental.flags.remoteMarketplace).toBe(false);
  });
});

describe("the page's place and words", () => {
  it("is the last category, its Features page reached at /settings/experimental/features", () => {
    expect(SETTINGS_CATEGORY_IDS.at(-1)).toBe("experimental");
    expect(firstPage("experimental")).toBe("experimental/features");
    expect(pageIdOf("experimental", "features")).toBe("experimental/features");
  });

  it("lists MCP servers under it only while the flag is on, as the gate says", () => {
    expect(xp.mcpServersOn()).toBe(false);
    expect(visiblePages("experimental", xp.pageGates())).toEqual(["experimental/features"]);
    takeFlags({ ...OFF, mcpServers: true });
    expect(xp.mcpServersOn()).toBe(true);
    expect(visiblePages("experimental", xp.pageGates())).toEqual(["experimental/features", "experimental/mcp-servers"]);
    // An older server sends no such flag: off.
    takeFlags(ON);
    expect(xp.mcpServersOn()).toBe(false);
  });

  it("lists Connected accounts under Security only while its flag is on", () => {
    expect(xp.connectedAccountsOn()).toBe(false);
    expect(visiblePages("security", xp.pageGates())).not.toContain("security/connected-accounts");
    takeFlags({ ...OFF, connectedAccounts: true });
    expect(xp.pageGates()).toEqual({ mcpServers: false, connectedAccounts: true });
    expect(visiblePages("security", xp.pageGates()).at(-1)).toBe("security/connected-accounts");
    expect(changedFlags(OFF, { ...OFF, connectedAccounts: true })).toEqual(["connectedAccounts"]);
    expect(words("connectedAccounts.label")).toBe("Connected accounts");
    expect(aroundLink(words("off.connectedAccounts")).after).toBe(".");
  });

  it("says what MCP servers does, and that the saved servers stay while it is off", () => {
    expect(words("mcpServers.label")).toBe("MCP servers");
    expect(words("mcpServers.hint")).toBe("Links to outside MCP servers, whose tools agents can use. While off, the saved servers stay but are not connected.");
    expect(aroundLink(words("mcpServers.now"))).toEqual({ before: "Now in the list: ", after: "" });
  });

  it("splits a note around its link", () => {
    expect(aroundLink(words("off.remote"))).toEqual({ before: "Remote sources are an experimental feature. Turn them on in ", after: "." });
    expect(aroundLink("no link")).toEqual({ before: "no link", after: undefined });
    expect(words("off.updatesVersion", { version: words("off.version", { version: "0.2.0", channel: "stable" }) })).toBe(
      "Papote 0.2.0 · stable channel. Updates are an experimental feature. Turn them on in {link}.",
    );
  });
});

describe("Advanced's summary with plugin updates off", () => {
  it("names the sources alone", async () => {
    const { advancedHint } = await import("../src/state/sourceRows");
    // The shell's own folder row: listed, and not saved.
    expect(advancedHint([], null, 1, false)).toBe("sources (1 for this run only)");
    expect(advancedHint(null, null, 1, false)).toBe("sources, update policy, checks");
  });
});
