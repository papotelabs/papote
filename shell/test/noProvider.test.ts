// "No AI provider found": when it opens (once per session, never while a provider is forced), the
// state it shows, its status line, and Detect again through the Settings page's calls.

import type { ProviderStatus } from "@bindings/ProviderStatus";
import type { ProvidersView } from "@bindings/ProvidersView";
import { createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";
import {
  clockTime, createNoProvider, envKey, howKey, kindLine, LOCAL_SERVER, needsProvider, offeredRows, phaseOf, serverPlace, serverWords,
  statusLine, usableProvider,
} from "../src/state/noProvider";
import type { ProvidersDeps } from "../src/state/providers";
import { pt } from "../src/state/providerStrings";

const row = (over: Partial<ProviderStatus> & { id: string }): ProviderStatus => ({
  label: over.id, kind: "api", state: "not-configured", detail: "", models: [], detectedModels: [], isDefault: false, defaultReason: null, problem: null, ...over,
});
const claude = row({ id: "claude-code", label: "Claude Code", kind: "outside-agent", detail: "claude not found", problem: "not-found" });
const claudeReady = row({ ...claude, state: "available", detail: "claude 2.1.319, signed in (claude.ai)", isDefault: true });
const anthropic = row({ id: "anthropic", label: "Anthropic API", detail: "ANTHROPIC_API_KEY is not set", problem: "no-key" });
const anthropicReady = row({ ...anthropic, state: "available", detail: "ANTHROPIC_API_KEY is set", isDefault: true });
const gemini = row({ id: "gemini-cli", label: "Gemini CLI", kind: "outside-agent", detail: "not found", problem: "not-found" });
const geminiReady = row({ ...gemini, state: "available", detail: "gemini at C:\\g\\gemini.cmd, signed in (Google account)", isDefault: true, problem: null });
const demo = row({ id: "demo", label: "Demo", kind: "demo", state: "available", isDefault: true });
const ollama = row({ id: "ollama", label: "Ollama", state: "not-configured", problem: "not-found" });
const AT = new Date(2026, 11, 4, 14, 2).getTime();
const view = (over: Partial<ProvidersView> = {}): ProvidersView => ({
  providers: [demo, anthropic, claude, ollama], detectedAt: AT, forcedBy: null, savedDefault: null, ...over,
});

describe("needsProvider", () => {
  it("is due when the demo is the unforced default and neither provider is available", () => {
    expect(needsProvider(view())).toBe(true);
  });
  it("is not due while the demo is forced", () => {
    expect(needsProvider(view({ forcedBy: "--provider" }))).toBe(false);
    expect(needsProvider(view({ forcedBy: "PAPOTE_PROVIDER" }))).toBe(false);
  });
  it("is not due when Claude Code or the Anthropic API is available", () => {
    expect(needsProvider(view({ providers: [claudeReady, anthropic, { ...demo, isDefault: false }] }))).toBe(false);
    expect(needsProvider(view({ providers: [anthropicReady, claude, { ...demo, isDefault: false }] }))).toBe(false);
  });
  it("counts neither the demo's nor Ollama's state: the dialog offers only its three providers", () => {
    expect(needsProvider(view({ providers: [demo, anthropic, claude, { ...ollama, state: "available" }] }))).toBe(true);
  });
  it("is not due when the default is another provider", () => {
    expect(needsProvider(view({ providers: [row({ id: "other", isDefault: true, state: "available" }), anthropic, claude] }))).toBe(false);
  });
});

describe("rows and readings", () => {
  it("lists Claude Code, the Anthropic API then Gemini CLI, whatever the view's order", () => {
    expect(offeredRows(view()).map((p) => p.id)).toEqual(["claude-code", "anthropic"]);
    expect(offeredRows(view({ providers: [gemini, demo, anthropic, claude] })).map((p) => p.id)).toEqual(["claude-code", "anthropic", "gemini-cli"]);
  });
  it("is not due when Gemini CLI is available", () => {
    expect(needsProvider(view({ providers: [geminiReady, anthropic, claude, { ...demo, isDefault: false }] }))).toBe(false);
    expect(usableProvider(view({ providers: [demo, { ...geminiReady, isDefault: false }] }))?.id).toBe("gemini-cli");
  });
  it("names the usable provider: the default among them, else the first available", () => {
    expect(usableProvider(view())).toBeNull();
    expect(usableProvider(view({ providers: [anthropicReady, { ...claudeReady, isDefault: false }] }))?.id).toBe("anthropic");
    expect(usableProvider(view({ providers: [demo, { ...claudeReady, isDefault: false }] }))?.id).toBe("claude-code");
  });
  it("says each provider's kind", () => {
    expect(kindLine("claude-code")).toBe("on your Claude subscription");
    expect(kindLine("anthropic")).toBe("pay as you go, with an API key");
    expect(kindLine("gemini-cli")).toBe("with your Google account or a Gemini API key");
    expect(kindLine("ollama")).toBeNull();
  });
});

describe("phaseOf and statusLine", () => {
  const time = clockTime(AT);
  it("is first shown before any Detect again", () => {
    const p = phaseOf({ view: view(), detecting: false, detected: false, error: null });
    expect(p).toEqual({ kind: "first" });
    expect(statusLine(p, AT, LOCAL_SERVER)).toBe(`Checked at ${time}, when Papote started.`);
    expect(statusLine(p, null, LOCAL_SERVER)).toBe("Not checked yet.");
  });
  it("is detecting while Detect again runs, whatever the view", () => {
    const p = phaseOf({ view: view(), detecting: true, detected: true, error: null });
    expect(p).toEqual({ kind: "detecting" });
    expect(statusLine(p, AT, LOCAL_SERVER)).toBe("Looking for claude, gemini and API keys…");
  });
  it("says nothing usable was found again", () => {
    const p = phaseOf({ view: view(), detecting: false, detected: true, error: null });
    expect(statusLine(p, AT, LOCAL_SERVER)).toBe(`Checked again at ${time}: still no provider Papote can use.`);
  });
  it("says Detect failed", () => {
    const p = phaseOf({ view: view(), detecting: false, detected: true, error: "claude timed out." });
    expect(statusLine(p, AT, LOCAL_SERVER)).toBe("Detect failed: claude timed out.");
  });
  it("is ready once a provider is usable, naming it", () => {
    const cc = phaseOf({ view: view({ providers: [claudeReady, anthropic] }), detecting: false, detected: true, error: null });
    expect(cc).toEqual({ kind: "ready", provider: claudeReady });
    expect(statusLine(cc, AT, LOCAL_SERVER)).toBe(`Checked again at ${time}: Claude Code found and signed in.`);
    const api = phaseOf({ view: view({ providers: [anthropicReady, claude] }), detecting: false, detected: true, error: null });
    expect(statusLine(api, AT, LOCAL_SERVER)).toBe(`Checked again at ${time}: Anthropic API found.`);
    const gem = phaseOf({ view: view({ providers: [geminiReady, anthropic, claude] }), detecting: false, detected: true, error: null });
    expect(statusLine(gem, AT, LOCAL_SERVER)).toBe(`Checked again at ${time}: Gemini CLI found and signed in.`);
  });
});

/** A call the test answers when it chooses. */
function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}
const settle = () => new Promise((r) => setTimeout(r, 0));

function harness() {
  const lists: ReturnType<typeof deferred<ProvidersView>>[] = [];
  const detects: ReturnType<typeof deferred<ProvidersView>>[] = [];
  const deps: ProvidersDeps = {
    list: () => { const d = deferred<ProvidersView>(); lists.push(d); return d.promise; },
    detect: () => { const d = deferred<ProvidersView>(); detects.push(d); return d.promise; },
    setDefault: () => Promise.reject(new Error("not used")),
    messageOf: (e) => (e instanceof Error ? e.message : String(e)),
  };
  const np = createRoot(() => createNoProvider(deps));
  return { np, lists, detects };
}

describe("createNoProvider", () => {
  it("opens when the first list says no provider is usable, and asks only once", async () => {
    const h = harness();
    h.np.start();
    expect(h.np.open()).toBe(false);
    h.lists[0]?.resolve(view());
    await settle();
    expect(h.np.open()).toBe(true);
    expect(h.np.phase()).toEqual({ kind: "first" });
    h.np.start();
    expect(h.lists).toHaveLength(1);
  });

  it("stays closed while the demo is forced", async () => {
    const h = harness();
    h.np.start();
    h.lists[0]?.resolve(view({ forcedBy: "--provider" }));
    await settle();
    expect(h.np.open()).toBe(false);
  });

  it("asks again after a failed list, until one answers", async () => {
    const h = harness();
    h.np.start();
    h.lists[0]?.reject(new Error("down"));
    await settle();
    h.np.start();
    h.lists[1]?.resolve(view());
    await settle();
    expect(h.np.open()).toBe(true);
  });

  it("detects again: busy, then still nothing, then ready and waiting for Start", async () => {
    const h = harness();
    h.np.start();
    h.lists[0]?.resolve(view());
    await settle();
    h.np.detect();
    expect(h.np.phase()).toEqual({ kind: "detecting" });
    h.detects[0]?.resolve(view());
    await settle();
    expect(h.np.phase()).toEqual({ kind: "again" });
    h.np.detect();
    h.detects[1]?.resolve(view({ providers: [claudeReady, anthropic] }));
    await settle();
    expect(h.np.phase()?.kind).toBe("ready");
    expect(h.np.open()).toBe(true);
    h.np.close();
    expect(h.np.open()).toBe(false);
  });

  it("says a failed Detect again", async () => {
    const h = harness();
    h.np.start();
    h.lists[0]?.resolve(view());
    await settle();
    h.np.detect();
    h.detects[0]?.reject(new Error("claude timed out"));
    await settle();
    expect(h.np.phase()).toEqual({ kind: "failed", message: "claude timed out" });
  });

  it("turns ready on a list pushed from elsewhere while it is open", async () => {
    const h = harness();
    h.np.start();
    h.lists[0]?.resolve(view());
    await vi.waitFor(() => { expect(h.np.open()).toBe(true); });
    h.np.take(view({ providers: [claudeReady, anthropic] }));
    expect(h.np.phase()?.kind).toBe("ready");
    expect(h.np.open()).toBe(true);
  });

  it("lets a list pushed before the first answer decide: a provider found meanwhile keeps it closed", async () => {
    const h = harness();
    h.np.start();
    h.np.take(view({ providers: [claudeReady, anthropic] }));
    const late = h.lists[0];
    late?.resolve(view());
    // Its decision runs as the answer settles, the page's handler one turn after: both done here.
    await late?.promise;
    await Promise.resolve();
    expect(h.np.open()).toBe(false);
    expect(h.np.phase()?.kind).toBe("ready");
    h.np.start();
    expect(h.lists).toHaveLength(1);
  });
});

describe("serverPlace: the setup lines say where to act", () => {
  it("counts the Tauri sidecar and loopback addresses as this computer", () => {
    expect(serverPlace({ sidecar: true, host: "10.0.0.5" })).toEqual({ kind: "local" });
    for (const host of ["127.0.0.1", "127.4.0.9", "localhost", "LOCALHOST.", "papote.localhost", "::1", "[::1]"]) {
      expect(serverPlace({ sidecar: false, host })).toEqual({ kind: "local" });
    }
  });
  it("counts any other address as remote, naming its host", () => {
    expect(serverPlace({ sidecar: false, host: "build-box.lan" })).toEqual({ kind: "remote", host: "build-box.lan" });
    expect(serverPlace({ sidecar: false, host: "192.168.1.20" })).toEqual({ kind: "remote", host: "192.168.1.20" });
    expect(serverPlace({ sidecar: false, host: "128.0.0.1" })).toEqual({ kind: "remote", host: "128.0.0.1" });
    expect(serverPlace({ sidecar: false, host: "localhost.example.com" })).toEqual({ kind: "remote", host: "localhost.example.com" });
  });
  it("is remote, unnamed, when the address is unknown", () => {
    expect(serverPlace({ sidecar: false, host: null })).toEqual({ kind: "remote", host: null });
    expect(serverPlace({ sidecar: false, host: " " })).toEqual({ kind: "remote", host: null });
  });

  const remote = serverPlace({ sidecar: false, host: "build-box.lan" });
  it("keeps the local lines for a local server", () => {
    expect(howKey("claude-code", LOCAL_SERVER)).toBe("np.how.claude-code");
    expect(howKey("anthropic", LOCAL_SERVER)).toBe("np.how.anthropic");
    expect(envKey(LOCAL_SERVER)).toBe("np.env");
    expect(serverWords(LOCAL_SERVER)).toBe("");
    expect(statusLine({ kind: "first" }, AT, LOCAL_SERVER)).toBe(`Checked at ${clockTime(AT)}, when Papote started.`);
  });
  it("says the setup happens on the server, naming its host", () => {
    expect(serverWords(remote)).toBe("the server (build-box.lan)");
    expect(serverWords({ kind: "remote", host: null })).toBe("the server's machine");
    expect(pt(howKey("claude-code", remote), { server: serverWords(remote), login: "claude auth login" }))
      .toBe("Install it on the server (build-box.lan), then sign in there with claude auth login. No key needed.");
    expect(pt(howKey("anthropic", remote), { key: "ANTHROPIC_API_KEY" }))
      .toBe("Create a key in the Claude Console and set ANTHROPIC_API_KEY in the server's environment, then restart the server.");
    expect(envKey(remote)).toBe("np.env.remote");
    expect(statusLine({ kind: "first" }, AT, remote)).toBe(`Checked at ${clockTime(AT)}, when the server started.`);
    expect(statusLine({ kind: "first" }, null, remote)).toBe("Not checked yet.");
  });
});

describe("howKey: the line follows the problem", () => {
  const remote = serverPlace({ sidecar: false, host: "build-box" });
  const parts = { server: "the server (build-box)", login: "claude auth login", update: "claude update", version: "claude --version" };
  it("says each Claude Code problem, locally", () => {
    expect(pt(howKey("claude-code", LOCAL_SERVER, "not-found"), parts)).toBe("Install it, then sign in with claude auth login. No key needed.");
    expect(pt(howKey("claude-code", LOCAL_SERVER, "too-old"), parts)).toBe("Update it with claude update, then press Detect again.");
    expect(pt(howKey("claude-code", LOCAL_SERVER, "not-signed-in"), parts)).toBe("Sign in with claude auth login, then press Detect again.");
    expect(pt(howKey("claude-code", LOCAL_SERVER, "check-failed"), parts))
      .toBe("Papote could not run it: check that claude --version works, then press Detect again.");
    expect(howKey("claude-code", LOCAL_SERVER, null)).toBe("np.how.claude-code");
  });
  it("says each Claude Code problem, on a remote server", () => {
    expect(pt(howKey("claude-code", remote, "not-found"), parts)).toBe("Install it on the server (build-box), then sign in there with claude auth login. No key needed.");
    expect(pt(howKey("claude-code", remote, "too-old"), parts)).toBe("Update it on the server (build-box) with claude update, then press Detect again.");
    expect(pt(howKey("claude-code", remote, "not-signed-in"), parts)).toBe("Sign in there, on the server (build-box), with claude auth login, then press Detect again.");
    expect(pt(howKey("claude-code", remote, "check-failed"), parts))
      .toBe("Papote could not run it on the server (build-box): check there that claude --version works, then press Detect again.");
  });
  const gparts = { server: "the server (build-box)", install: "npm install -g @google/gemini-cli", gemini: "gemini", geminiKey: "GEMINI_API_KEY" };
  it("says each Gemini CLI problem, locally", () => {
    expect(pt(howKey("gemini-cli", LOCAL_SERVER, "not-found"), gparts))
      .toBe("Install it with npm install -g @google/gemini-cli, then run gemini once to sign in with a Google account, or set GEMINI_API_KEY and start Papote again.");
    expect(pt(howKey("gemini-cli", LOCAL_SERVER, "not-signed-in"), gparts))
      .toBe("Run gemini once to sign in with a Google account, then press Detect again; or set GEMINI_API_KEY and start Papote again.");
    expect(howKey("gemini-cli", LOCAL_SERVER, null)).toBe("np.how.gemini-cli");
    expect(howKey("gemini-cli", LOCAL_SERVER, "too-old")).toBe("np.how.gemini-cli");
  });
  it("says each Gemini CLI problem, on a remote server", () => {
    expect(pt(howKey("gemini-cli", remote, "not-found"), gparts))
      .toBe("Install it on the server (build-box) with npm install -g @google/gemini-cli, then run gemini there once to sign in with a Google account, or set GEMINI_API_KEY in the server's environment and restart the server.");
    expect(pt(howKey("gemini-cli", remote, "not-signed-in"), gparts))
      .toBe("Run gemini there, on the server (build-box), once to sign in with a Google account, then press Detect again; or set GEMINI_API_KEY in the server's environment and restart the server.");
  });
  it("keeps the Anthropic line for any problem but a locked secret store, which says to unlock it", () => {
    expect(howKey("anthropic", LOCAL_SERVER, "no-key")).toBe("np.how.anthropic");
    expect(howKey("anthropic", remote, "no-key")).toBe("np.how.anthropic.remote");
    expect(pt(howKey("anthropic", LOCAL_SERVER, "locked"), { key: "ANTHROPIC_API_KEY" }))
      .toBe("The secret store is locked, so Papote cannot read a key saved there. Unlock it and Papote looks again; or set ANTHROPIC_API_KEY and start Papote again.");
    expect(howKey("anthropic", remote, "locked")).toBe("np.how.anthropic.locked.remote");
    expect(pt("np.how.anthropic.locked.remote", { key: "ANTHROPIC_API_KEY" }))
      .toBe("The secret store is locked, so Papote cannot read a key saved there. Unlock it and Papote looks again; or set ANTHROPIC_API_KEY in the server's environment and restart the server.");
  });
});

describe("serverPlace: named by the address the shell connects to", () => {
  it("never takes the name from hello alone: it follows the address in parentheses when it differs", () => {
    expect(serverPlace({ sidecar: false, host: "10.0.0.5", helloHost: "trusted-box" })).toEqual({ kind: "remote", host: "10.0.0.5 (trusted-box)" });
    expect(serverPlace({ sidecar: false, host: "build-box.lan", helloHost: "BUILD-BOX.lan" })).toEqual({ kind: "remote", host: "build-box.lan" });
    expect(serverPlace({ sidecar: false, host: "127.0.0.1", helloHost: "x", remote: true })).toEqual({ kind: "remote", host: "127.0.0.1 (x)" });
  });
  it("cuts a long name a server gave, and names the host from hello only when there is no address yet", () => {
    expect(serverPlace({ sidecar: false, host: "a.example", helloHost: "n".repeat(200) })).toEqual({ kind: "remote", host: `a.example (${"n".repeat(64)})` });
    expect(serverPlace({ sidecar: false, host: null, helloHost: "build-box" })).toEqual({ kind: "remote", host: "build-box" });
  });
});

describe("serverPlace: the host from hello", () => {
  it("falls back to the address when hello gave none", () => {
    expect(serverPlace({ sidecar: false, host: "10.0.0.5", helloHost: null })).toEqual({ kind: "remote", host: "10.0.0.5" });
    expect(serverPlace({ sidecar: false, host: "10.0.0.5", helloHost: " " })).toEqual({ kind: "remote", host: "10.0.0.5" });
  });
  it("never lets the host name decide locality", () => {
    expect(serverPlace({ sidecar: true, host: "10.0.0.5", helloHost: "build-box" })).toEqual({ kind: "local" });
    expect(serverPlace({ sidecar: false, host: "127.0.0.1", helloHost: "build-box" })).toEqual({ kind: "local" });
    expect(serverPlace({ sidecar: false, host: "10.0.0.5", helloHost: "localhost" })).toEqual({ kind: "remote", host: "10.0.0.5 (localhost)" });
  });
});
