// A provider's browser sign-in (design: Connected accounts › 4.2; mockup accounts/Waiting for
// browser sign-in): the address opened and kept for Open the page again, an address that cannot be
// opened cancels, a failure to start in words, the wait ending on the topic in either order of
// the answer and the topic's change, Cancel, and a sign-in another window started.

import type { ConnectEnd } from "@bindings/ConnectEnd";
import type { ProviderView } from "@bindings/ProviderView";
import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";
import { createConnectFlow, endKey, type ConnectDeps } from "../src/state/accountConnect";
import type { OpenResult } from "../src/state/external";

const ADDRESS = "https://accounts.google.com/o/oauth2/v2/auth?state=x";

const provider = (over: Partial<ProviderView> = {}): ProviderView => ({
  id: "google", name: "Google", ownClient: true, clientId: "id-1", clientSecretSet: true, needsClientSecret: true,
  needsOwnClient: false, words: null, connecting: false, lastConnect: null, scopes: [], ...over,
});

const ended = (over: Partial<ConnectEnd> = {}): ConnectEnd => ({ connected: true, account: "acc_1", missingScopes: [], refusal: null, words: null, ...over });

function setup(over: Partial<ConnectDeps> = {}) {
  const opened: string[] = [];
  const cancelled: string[] = [];
  const asked: { provider: string; account: string | null }[] = [];
  const deps: ConnectDeps = {
    connect: (p, account) => { asked.push({ provider: p, account }); return Promise.resolve({ address: ADDRESS }); },
    cancel: (p) => { cancelled.push(p); return Promise.resolve(); },
    open: (url): Promise<OpenResult> => { opened.push(url); return Promise.resolve("browser"); },
    failed: (error, p) => `${p.name}: ${error instanceof Error ? error.message : String(error)}`,
    words: { refused: "not https", openFailed: "no browser" },
    ...over,
  };
  const flow = createRoot(() => createConnectFlow(deps));
  return { flow, opened, cancelled, asked };
}

describe("a sign-in", () => {
  it("opens the address the server answers, keeps it, and waits", async () => {
    const { flow, opened, asked } = setup();
    await flow.start(provider());
    expect(asked).toEqual([{ provider: "google", account: null }]);
    expect(opened).toEqual([ADDRESS]);
    expect(flow.entry("google")).toMatchObject({ phase: "waiting", address: ADDRESS, account: null, error: null });
    expect(flow.waiting(provider())).toBe(true);
    expect(flow.anyRunning()).toBe(true);
  });

  it("names the account of a Reconnect", async () => {
    const { flow, asked } = setup();
    await flow.start(provider(), "acc_1");
    expect(asked).toEqual([{ provider: "google", account: "acc_1" }]);
    expect(flow.entry("google").account).toBe("acc_1");
  });

  it("opens the page again with the address kept", async () => {
    const { flow, opened } = setup();
    await flow.start(provider());
    await flow.reopen("google");
    expect(opened).toEqual([ADDRESS, ADDRESS]);
    expect(flow.entry("google").phase).toBe("waiting");
  });

  it("cancels it when the address cannot be opened, and says why", async () => {
    const refused = setup({ open: () => Promise.resolve("refused") });
    await refused.flow.start(provider());
    expect(refused.cancelled).toEqual(["google"]);
    expect(refused.flow.entry("google")).toMatchObject({ phase: "idle", error: "not https", address: null });

    const failed = setup({ open: () => Promise.resolve("failed") });
    await failed.flow.start(provider());
    expect(failed.flow.entry("google").error).toBe("no browser");
  });

  it("says why it could not start, in the caller's words, and waits for nothing", async () => {
    const { flow, opened } = setup({ connect: () => Promise.reject(new Error("needs your own client")) });
    await flow.start(provider());
    expect(opened).toEqual([]);
    expect(flow.entry("google")).toMatchObject({ phase: "idle", error: "Google: needs your own client" });
    expect(flow.waiting(provider())).toBe(false);
    flow.clearError("google");
    expect(flow.entry("google").error).toBeNull();
  });

  it("ends once the topic shows the provider connecting, then no longer", async () => {
    const { flow } = setup();
    await flow.start(provider());
    // The answer came before the topic's change: still waiting.
    flow.observe([provider()]);
    expect(flow.running("google")).toBe(true);
    flow.observe([provider({ connecting: true })]);
    expect(flow.running("google")).toBe(true);
    flow.observe([provider({ connecting: false, lastConnect: ended() })]);
    expect(flow.entry("google")).toMatchObject({ phase: "idle", address: null, error: null });
    expect(flow.anyRunning()).toBe(false);
  });

  it("ends on a new lastConnect even when the connecting state was never seen", async () => {
    const before = ended({ connected: false, refusal: "failed", words: "time-out" });
    const { flow } = setup();
    await flow.start(provider({ lastConnect: before }));
    flow.observe([provider({ lastConnect: before })]);
    expect(flow.running("google")).toBe(true);
    flow.observe([provider({ lastConnect: ended() })]);
    expect(flow.running("google")).toBe(false);
  });

  it("ends when the provider is gone", async () => {
    const { flow } = setup();
    await flow.start(provider());
    flow.observe([]);
    expect(flow.running("google")).toBe(false);
  });

  it("asks the server to cancel, even a sign-in another window started, and keeps quiet about its end", async () => {
    const { flow, cancelled } = setup();
    // Another window's: the server says it waits, this shell started nothing.
    expect(flow.waiting(provider({ connecting: true }))).toBe(true);
    expect(flow.entry("google").address).toBeNull();
    await flow.cancel("google");
    expect(cancelled).toEqual(["google"]);
    expect(flow.entry("google").quiet).toBe(true);
    // The next start speaks again.
    await flow.start(provider());
    expect(flow.entry("google").quiet).toBe(false);
  });

  it("opens nothing when cancelled while the server answered", async () => {
    let answer: (v: { address: string }) => void = () => undefined;
    const { flow, opened } = setup({ connect: () => new Promise((r) => { answer = r; }) });
    const started = flow.start(provider());
    expect(flow.entry("google").phase).toBe("starting");
    await flow.cancel("google");
    answer({ address: ADDRESS });
    await started;
    expect(opened).toEqual([]);
    expect(flow.running("google")).toBe(false);
  });

  it("tells one ending from another by its whole content", () => {
    expect(endKey(null)).toBe("");
    expect(endKey(ended())).toBe(endKey(ended()));
    expect(endKey(ended())).not.toBe(endKey(ended({ missingScopes: ["gmail.send"] })));
  });
});
