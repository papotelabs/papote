// The sources store: read on watch, again on `plugin.sourcesChanged` and after a reconnect, an
// older answer never over a newer one, a row's refusal kept on that row, and what a removal says.

import type { PluginSourcesResult } from "@bindings/PluginSourcesResult";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { source } from "./sourceFixtures";

type Call = { method: string; params: unknown };

const fake = vi.hoisted(() => {
  const calls: { method: string; params: unknown }[] = [];
  const answers: ((method: string, params: unknown) => Promise<unknown>)[] = [];
  const changed = new Set<() => void>();
  const ready = new Set<() => void>();
  return {
    calls,
    answers,
    changed,
    ready,
    connection: {
      request: (method: string, params: unknown) => {
        calls.push({ method, params });
        const next = answers.shift();
        return next ? next(method, params) : Promise.reject(new Error(`no answer for ${method}`));
      },
      onPluginSourcesChanged: (h: () => void) => { changed.add(h); return () => changed.delete(h); },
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
const { editSource, loadSources, moveSource, removeSource, setSourceEnabled, sourcesState, visibleSources, watchSources } = await import("../src/state/pluginSources");

/** The source listed at `i`, which the test has just read. */
function row(i: number) {
  const view = sourcesState.sources[i];
  if (view === undefined) throw new Error(`no source at ${i}`);
  return view;
}

const listed = (ids: string[]): PluginSourcesResult => ({
  sources: ids.map((id) => source(id)),
  updates: { policy: "ask", checkAtStart: true, checkDaily: true },
});

function answer(value: unknown) {
  fake.answers.push(() => Promise.resolve(value));
}

const flush = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  fake.calls.length = 0;
  fake.answers.length = 0;
});

describe("pluginSources", () => {
  it("reads on watch, on sourcesChanged and on reconnect, and stops listening when unwatched", async () => {
    answer(listed(["papote", "acme"]));
    const stop = watchSources();
    await flush();
    expect(sourcesState.load.status).toBe("ready");
    expect(sourcesState.sources.map((s) => s.id)).toEqual(["papote", "acme"]);

    answer(listed(["acme", "papote"]));
    for (const h of fake.changed) h();
    await flush();
    expect(sourcesState.sources.map((s) => s.id)).toEqual(["acme", "papote"]);

    answer(listed(["acme"]));
    for (const h of fake.ready) h();
    await flush();
    expect(sourcesState.sources.map((s) => s.id)).toEqual(["acme"]);

    stop();
    expect(fake.changed.size).toBe(0);
    expect(fake.ready.size).toBe(0);
  });

  it("keeps the newer answer when an older one comes late", async () => {
    let late: (v: unknown) => void = () => undefined;
    fake.answers.push(() => new Promise((r) => { late = r; }));
    answer(listed(["new"]));
    const first = loadSources();
    const second = loadSources();
    await second;
    late(listed(["old"]));
    await first;
    expect(sourcesState.sources.map((s) => s.id)).toEqual(["new"]);
  });

  it("keeps a list shown when a later read fails", async () => {
    fake.answers.push(() => Promise.reject(new Error("socket closed")));
    await loadSources();
    expect(sourcesState.load.status).toBe("ready");
  });

  it("sends the change and keeps a refusal on its row", async () => {
    answer(listed(["papote", "acme"]));
    await loadSources();
    const papote = row(0);
    fake.answers.push(() => Promise.reject(new RpcFailure({ code: codes.conflict, message: "no", data: { reason: "built-in", id: "papote" } })));
    expect(await setSourceEnabled(papote, false)).toBe(false);
    expect((fake.calls.at(-1) as Call)).toEqual({ method: "plugin.sourceUpdate", params: { id: "papote", enabled: false } });
    expect(sourcesState.errors.papote).toBe("Papote's own source can be turned off and its channel changed, nothing else.");
    expect(sourcesState.busy.papote).toBeUndefined();

    answer({ order: ["acme", "papote"] });
    expect(await moveSource(row(1), "up")).toBe(true);
    expect(fake.calls.at(-1)).toEqual({ method: "plugin.sourceMove", params: { id: "acme", before: "papote" } });
    expect(await moveSource(row(1), "down")).toBe(false);
  });

  it("edits a name and badge: the badge confirmation first, then with confirmBadge", async () => {
    answer(listed(["papote", "acme"]));
    await loadSources();
    const acme = row(1);
    const refuse = (data: unknown) => () => Promise.reject(new RpcFailure({ code: codes.conflict, message: "no", data }));
    fake.answers.push(refuse({ reason: "badge-needs-confirmation", badge: "Acme Corp" }));
    expect(await editSource(acme, { name: "Acme plugins", badge: "Acme Corp" }, false)).toEqual({ kind: "refused", placed: { at: "confirm", badge: "Acme Corp" } });
    expect(fake.calls.at(-1)).toEqual({ method: "plugin.sourceUpdate", params: { id: "acme", name: "Acme plugins", badge: "Acme Corp" } });

    answer(source("acme", { name: "Acme plugins", badge: "Acme Corp" }));
    expect(await editSource(acme, { name: "Acme plugins", badge: "Acme Corp" }, true)).toEqual({ kind: "saved" });
    expect(fake.calls.at(-1)).toEqual({ method: "plugin.sourceUpdate", params: { id: "acme", name: "Acme plugins", badge: "Acme Corp", confirmBadge: true } });
    expect(sourcesState.busy.acme).toBeUndefined();

    fake.answers.push(refuse({ reason: "name-reserved", name: "Papote Catalogue" }));
    const refused = await editSource(acme, { name: "Papote Catalogue" }, false);
    expect(refused).toMatchObject({ kind: "refused", placed: { at: "name" } });
    expect(sourcesState.errors.acme).toBeUndefined();

    fake.answers.push(() => Promise.reject(new Error("socket closed")));
    expect(await editSource(acme, { badge: null }, false)).toEqual({ kind: "failed", message: "socket closed" });
  });

  it("says which plugins stay installed after a removal", async () => {
    answer(listed(["papote", "acme"]));
    await loadSources();
    answer({ installedFrom: ["git", "chef"], warnings: [] });
    await removeSource(row(1), (id) => ({ git: "Git", chef: "Chef agent" })[id] ?? id);
    expect(fake.calls.at(-1)).toEqual({ method: "plugin.sourceRemove", params: { id: "acme" } });
    expect(sourcesState.removed?.text).toBe("acme removed. Git and Chef agent stay installed and are no longer updated.");
  });
});

describe("visibleSources", () => {
  const all = [source("a", { kind: "papote-catalogue" }), source("b", { kind: "local-folder" }), source("c", { kind: "offline-export" }), source("d", { kind: "local-folder" })];
  it("keeps every source with Remote marketplace on", () => {
    expect(visibleSources(all, true).map((s) => s.id)).toEqual(["a", "b", "c", "d"]);
  });
  it("keeps local folders and offline exports with it off, in order", () => {
    expect(visibleSources(all, false).map((s) => s.id)).toEqual(["b", "c", "d"]);
  });
});
