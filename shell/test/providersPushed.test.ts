// Settings › Providers & models and `providers.changed`: a pushed list shows at once, an older
// answer (a list asked before it, an action's answer overtaken by it) never covers it, a list
// asked after it (a reconnection) still answers, and an action in progress still ends. Stand-in
// providers only.

import type { ProviderStatus } from "@bindings/ProviderStatus";
import type { ProvidersView } from "@bindings/ProvidersView";
import { describe, expect, it, vi } from "vitest";
import { createProvidersPage, type ProvidersDeps } from "../src/state/providers";

const row = (id: string, over: Partial<ProviderStatus> = {}): ProviderStatus => ({
  id, label: id.toUpperCase(), kind: "api", state: "available", detail: `${id} answered`, models: [], detectedModels: [],
  isDefault: false, defaultReason: null, problem: null, ...over,
});
/** A view told apart by its detection time. */
const view = (detectedAt: number, over: Partial<ProvidersView> = {}): ProvidersView => ({
  providers: [row("alpha", { isDefault: true }), row("beta")], detectedAt, forcedBy: null, savedDefault: null, ...over,
});

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}
type Call = ReturnType<typeof deferred<ProvidersView>>;

function page() {
  const lists: Call[] = [];
  const detects: Call[] = [];
  const defaults: Call[] = [];
  const call = (into: Call[]) => () => { const d = deferred<ProvidersView>(); into.push(d); return d.promise; };
  const deps: ProvidersDeps = {
    list: call(lists),
    detect: call(detects),
    setDefault: call(defaults),
    messageOf: (e) => (e instanceof Error ? e.message : String(e)),
  };
  return { p: createProvidersPage(deps), lists, detects, defaults };
}

/** Lets an answer already settled reach the page's handler. */
async function answered(d: Call | undefined): Promise<void> {
  await d?.promise.catch(() => undefined);
  await Promise.resolve();
}

describe("a pushed list on the page", () => {
  it("shows at once, even before the first list answers, and that list answering later is dropped", async () => {
    const f = page();
    f.p.load();
    expect(f.p.state.status).toBe("loading");
    f.p.take(view(2));
    expect(f.p.state).toMatchObject({ status: "ready", error: null, view: { detectedAt: 2 } });
    f.lists[0]?.resolve(view(1));
    await answered(f.lists[0]);
    expect(f.p.state.view?.detectedAt).toBe(2);
    expect(f.p.state.status).toBe("ready");
  });

  it("replaces a failed first list's error with the view", async () => {
    const f = page();
    f.p.load();
    f.lists[0]?.reject(new Error("Not connected"));
    await vi.waitFor(() => { expect(f.p.state.status).toBe("error"); });
    f.p.take(view(3));
    expect(f.p.state).toMatchObject({ status: "ready", error: null, view: { detectedAt: 3 } });
  });

  it("lets a list asked after it answer: a reconnection reads what the server has now", async () => {
    const f = page();
    f.p.take(view(2));
    f.p.load();
    f.lists[0]?.resolve(view(4));
    await vi.waitFor(() => { expect(f.p.state.view?.detectedAt).toBe(4); });
  });

  it("keeps the view when a list asked after it fails", async () => {
    const f = page();
    f.p.take(view(2));
    f.p.load();
    f.lists[0]?.reject(new Error("Not connected"));
    await vi.waitFor(() => { expect(f.p.state.error).toBe("Not connected"); });
    expect(f.p.state.status).toBe("ready");
    expect(f.p.state.view?.detectedAt).toBe(2);
  });

  it("wins over the answer of a Detect running when it came, and the Detect still ends", async () => {
    const f = page();
    f.p.detect();
    f.p.take(view(7, { savedDefault: "beta" }));
    expect(f.p.state.busy).toEqual({ kind: "detect" });
    f.detects[0]?.resolve(view(6));
    await vi.waitFor(() => { expect(f.p.state.busy).toBeNull(); });
    expect(f.p.state.view).toMatchObject({ detectedAt: 7, savedDefault: "beta" });
    expect(f.p.state.actionError).toBeNull();
    // The next action, with no push meanwhile, shows its own answer again.
    f.p.detect();
    f.detects[1]?.resolve(view(8));
    await vi.waitFor(() => { expect(f.p.state.view?.detectedAt).toBe(8); });
  });

  it("takes a push that follows an action's answer, the window's own change told back", async () => {
    const f = page();
    f.p.setDefault("beta");
    f.defaults[0]?.resolve(view(1, { savedDefault: "beta" }));
    await vi.waitFor(() => { expect(f.p.state.busy).toBeNull(); });
    f.p.take(view(1, { savedDefault: "beta", providers: [row("beta", { isDefault: true })] }));
    expect(f.p.state.view?.providers.map((r) => r.id)).toEqual(["beta"]);
  });

  it("keeps a pushed view when a change of default is refused meanwhile", async () => {
    const f = page();
    f.p.setDefault("beta");
    f.p.take(view(5));
    f.defaults[0]?.reject(new Error("forced by PAPOTE_PROVIDER"));
    await vi.waitFor(() => { expect(f.p.state.busy).toBeNull(); });
    expect(f.p.state.actionError).toEqual({ kind: "default", message: "forced by PAPOTE_PROVIDER" });
    expect(f.p.state.view?.detectedAt).toBe(5);
  });
});
