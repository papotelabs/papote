// The `providers.changed` notification off the wire (api/providersWire.ts): a whole
// `ProvidersView` reads as one, anything malformed is dropped whole. Stand-in providers only.

import type { ProviderStatus } from "@bindings/ProviderStatus";
import type { ProvidersView } from "@bindings/ProvidersView";
import { describe, expect, it } from "vitest";
import { parseIncoming } from "../src/api/incomingWire";
import { PushedEvents } from "../src/api/connectionEvents";
import { providersChangedOf } from "../src/api/providersWire";

const alpha: ProviderStatus = {
  id: "alpha", label: "Alpha", kind: "outside-agent", state: "available", detail: "alpha 1.0 found",
  models: [{ id: "a1", label: "A1", takesEffort: true, takesImages: false, defaultEffort: null }], detectedModels: [],
  isDefault: true, defaultReason: "found first", problem: null,
};
const good: ProvidersView = {
  providers: [
    alpha,
    {
      id: "beta", label: "Beta", kind: "api", state: "not-configured", detail: "no key", models: [], detectedModels: [],
      isDefault: false, defaultReason: null, problem: "no-key",
    },
    {
      id: "gamma", label: "Gamma", kind: "demo", state: "not-supported-yet", detail: "", models: [], detectedModels: ["g"],
      isDefault: false, defaultReason: null, problem: null,
    },
  ],
  detectedAt: 1_700_000_000_000, forcedBy: null, savedDefault: "beta",
};
const frame = (params: unknown) => JSON.stringify({ jsonrpc: "2.0", method: "providers.changed", params });
const withRow = (over: Record<string, unknown>) => ({ ...good, providers: [{ ...alpha, ...over }] });

describe("providers.changed", () => {
  it("reads a whole view, a forced one and one never detected", () => {
    expect(providersChangedOf(good)).toEqual(good);
    expect(providersChangedOf({ ...good, forcedBy: "--provider", detectedAt: null, savedDefault: null })).toMatchObject({ forcedBy: "--provider", detectedAt: null });
    expect(providersChangedOf({ ...good, forcedBy: "PAPOTE_PROVIDER" })?.forcedBy).toBe("PAPOTE_PROVIDER");
    expect(providersChangedOf({ ...good, providers: [] })?.providers).toEqual([]);
    // A row an older server sent without `problem` reads as having none.
    expect(providersChangedOf(withRow({ problem: undefined }))?.providers[0]?.problem).toBeNull();
  });

  it("drops a view that does not read as one, whole", () => {
    for (const bad of [
      null, [], "x", {}, { ...good, providers: "none" },
      { ...good, detectedAt: "now" }, { ...good, detectedAt: Number.NaN }, { ...good, savedDefault: 3 }, { ...good, forcedBy: "elsewhere" },
      { ...good, providers: [null] },
      withRow({ id: "" }), withRow({ label: 1 }), withRow({ detail: null }), withRow({ kind: "other" }), withRow({ state: "gone" }),
      withRow({ isDefault: "yes" }), withRow({ defaultReason: 1 }), withRow({ models: {} }), withRow({ models: [{ id: "m" }] }),
      withRow({ detectedModels: [1] }), withRow({ problem: "unknown" }),
    ]) {
      expect(providersChangedOf(bad)).toBeNull();
    }
  });

  it("arrives as a providers-changed message, and a malformed one is dropped", () => {
    expect(parseIncoming(frame(good))).toEqual({ kind: "providers-changed", view: good });
    expect(parseIncoming(frame({ providers: 1 }))).toBeNull();
  });

  it("reaches the handlers of onProvidersChanged until they stop listening", () => {
    class Events extends PushedEvents {
      receive(view: ProvidersView): void { this.each(this.listeners["providers-changed"], { kind: "providers-changed", view }); }
    }
    const events = new Events(() => undefined);
    const seen: (number | null)[] = [];
    const stop = events.onProvidersChanged((view) => { seen.push(view.detectedAt); });
    events.receive(good);
    stop();
    events.receive({ ...good, detectedAt: 2 });
    expect(seen).toEqual([good.detectedAt]);
  });
});
