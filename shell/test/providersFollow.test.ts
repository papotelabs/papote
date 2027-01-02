// `providers.changed` followed app-wide (state/providersFollow.ts): the chip's rows take the pushed
// list over an older `providers.list` still on its way, the chip's options are listed again with
// the ones shown kept meanwhile, nothing is written to the server, and the `hello` reloads still
// run. Stand-in providers only; the connection is a fake.

import type { ProviderStatus } from "@bindings/ProviderStatus";
import type { ProvidersView } from "@bindings/ProvidersView";
import { afterEach, describe, expect, it, vi } from "vitest";

interface Call { method: string; params: unknown; resolve: (v: unknown) => void; reject: (e: unknown) => void; answer: Promise<unknown> }
const fake = vi.hoisted(() => ({ calls: [] as Call[], ready: [] as (() => void)[], changed: [] as ((view: unknown) => void)[] }));

vi.mock("../src/state/client", () => ({
  connection: {
    request: (method: string, params: unknown) => {
      let resolve!: (v: unknown) => void;
      let reject!: (e: unknown) => void;
      const answer = new Promise((res, rej) => { resolve = res; reject = rej; });
      fake.calls.push({ method, params, resolve, reject, answer });
      return answer;
    },
    onReady: (h: () => void) => { fake.ready.push(h); return () => undefined; },
    onProvidersChanged: (h: (view: unknown) => void) => { fake.changed.push(h); return () => undefined; },
  },
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));

import { choices, setChoices } from "../src/state/choices";
import { providerRows, loadProviderRows, setProviderRows } from "../src/state/providerRows";
import { startProvidersFollow } from "../src/state/providersFollow";

const row = (id: string, over: Partial<ProviderStatus> = {}): ProviderStatus => ({
  id, label: id.toUpperCase(), kind: "api", state: "available", detail: "", models: [], detectedModels: [],
  isDefault: false, defaultReason: null, problem: null, ...over,
});
const view = (detectedAt: number, ...ids: string[]): ProvidersView => ({
  providers: ids.map((id) => row(id)), detectedAt, forcedBy: null, savedDefault: null,
});
const options = (...models: string[]) => ({
  agents: [{ name: "assistant", label: "Assistant" }],
  providers: [{ id: "alpha", label: "ALPHA", kind: "api" as const, reason: null, defaultModel: models[0] ?? "", models: models.map((m) => ({ id: m, label: m, takesEffort: false, takesImages: false, defaultEffort: null })) }],
});

const callsOf = (method: string) => fake.calls.filter((c) => c.method === method);
const push = (v: ProvidersView) => { for (const h of fake.changed) h(v); };
/** Lets a settled answer reach its store's handler, which awaits it before this does. */
async function handled(call: Call | undefined): Promise<void> {
  await call?.answer.catch(() => undefined);
  await Promise.resolve();
}

afterEach(() => {
  fake.calls.length = 0;
  setProviderRows({ view: null });
  setChoices({ status: "loading", error: null, options: null });
});

describe("following providers.changed", () => {
  it("listens once, however often it is started", () => {
    startProvidersFollow();
    startProvidersFollow();
    expect(fake.changed).toHaveLength(1);
  });

  it("gives the rows the pushed list, over an older providers.list answering after it", async () => {
    startProvidersFollow();
    loadProviderRows();
    const older = callsOf("providers.list")[0];
    push(view(2, "alpha", "beta"));
    expect(providerRows.view?.detectedAt).toBe(2);
    older?.resolve(view(1, "alpha"));
    await handled(older);
    expect(providerRows.view?.providers.map((r) => r.id)).toEqual(["alpha", "beta"]);
  });

  it("lists the chip's options again, keeping those shown until the new ones answer, and writes nothing", async () => {
    startProvidersFollow();
    setChoices({ status: "ready", error: null, options: options("small") });
    push(view(3, "alpha"));
    expect(choices.status).toBe("ready");
    expect(choices.options?.providers[0]?.models.map((m) => m.id)).toEqual(["small"]);
    const asked = callsOf("conversation.choices");
    expect(asked).toHaveLength(1);
    expect(asked[0]?.params).toEqual({});
    asked[0]?.resolve(options("small", "large"));
    await vi.waitFor(() => { expect(choices.options?.providers[0]?.models.map((m) => m.id)).toEqual(["small", "large"]); });
    // Only reads: no choice, default or draft goes back to the server.
    expect(fake.calls.map((c) => c.method)).toEqual(["conversation.choices"]);
  });

  it("shows loading when no options were shown yet, and the newest of two pushes' answers wins", async () => {
    startProvidersFollow();
    push(view(4, "alpha"));
    expect(choices.status).toBe("loading");
    push(view(5, "alpha", "beta"));
    const [first, second] = callsOf("conversation.choices");
    second?.resolve(options("new"));
    first?.resolve(options("old"));
    await vi.waitFor(() => { expect(choices.status).toBe("ready"); });
    await handled(first);
    expect(choices.options?.providers[0]?.models[0]?.id).toBe("new");
    expect(providerRows.view?.detectedAt).toBe(5);
  });

  it("says when the options could not be listed again", async () => {
    startProvidersFollow();
    setChoices({ status: "ready", error: null, options: options("small") });
    push(view(6, "alpha"));
    callsOf("conversation.choices")[0]?.reject(new Error("Not connected"));
    await vi.waitFor(() => { expect(choices.status).toBe("error"); });
    expect(choices.error).toBe("Not connected");
  });

  it("still lists both again on hello, past a push", async () => {
    startProvidersFollow();
    push(view(7, "alpha"));
    fake.calls.length = 0;
    for (const h of fake.ready) h();
    expect(callsOf("providers.list")).toHaveLength(1);
    expect(callsOf("conversation.choices")).toHaveLength(1);
    callsOf("providers.list")[0]?.resolve(view(8, "beta"));
    await vi.waitFor(() => { expect(providerRows.view?.detectedAt).toBe(8); });
  });
});
