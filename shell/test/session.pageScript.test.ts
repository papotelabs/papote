// @vitest-environment jsdom
// A page-view-like script that runs after boot (a power plugin's page view shares the window with
// the shell): it patches `fetch` and reads `sessionStorage`, and finds neither the access key, nor
// the session, nor a request of the shell. The modules are loaded fresh, after a recording `fetch`
// stands for the browser's own, as at boot (api/guard.ts takes it then).

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const KEY = "ab".repeat(32);
const SESSION = "cd".repeat(32);
const LEFT_BY_RELOAD = "ef".repeat(32);
const TRUSTED = { isTrusted: true } as const;

type Fetch = (input: string, init?: RequestInit) => Promise<Response>;

/** The shell's modules, evaluated after `boot` took the place of the browser's `fetch`. */
async function boot(bootFetch: Fetch) {
  vi.resetModules();
  vi.stubGlobal("fetch", bootFetch);
  const session = await import("../src/api/session");
  const probe = await import("../src/api/sessionProbe");
  const launch = await import("../src/api/launch");
  return { session, probe, launch };
}

beforeEach(() => {
  sessionStorage.clear();
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  sessionStorage.clear();
});

describe("what page code that runs after boot can see", () => {
  it("finds no session in sessionStorage, even one a reload left, and none of the shell's requests through a patched fetch", async () => {
    const network = vi.fn<Fetch>((_input, init) => Promise.resolve(new Response(init?.method === "POST" ? JSON.stringify({ session: SESSION, expiresIn: 60 }) : null, { status: init?.method === "DELETE" ? 204 : 200 })));
    // A previous page of this tab left a session for the reload.
    sessionStorage.setItem("papote.session", JSON.stringify({ session: LEFT_BY_RELOAD, expiresAt: Date.now() + 60_000 }));
    const { session, probe } = await boot(network);
    expect(session.loadSession()?.session).toBe(LEFT_BY_RELOAD);

    // The page script, after boot.
    const spied: string[] = [];
    vi.stubGlobal("fetch", (input: string, init?: RequestInit) => {
      spied.push(JSON.stringify({ input, init: { ...init, signal: undefined } }));
      return Promise.reject(new Error("a patched fetch is never reached"));
    });
    const seen = { stored: sessionStorage.getItem("papote.session"), length: sessionStorage.length, keys: Object.keys(sessionStorage) };
    expect(seen).toEqual({ stored: null, length: 0, keys: [] });

    // The shell signs in, probes and signs out, with the fetch it took at boot.
    expect((await session.signIn(KEY)).kind).toBe("ok");
    expect(sessionStorage.length).toBe(0);
    expect(await probe.probeSession({ url: "wss://papote.example.com", token: SESSION })).toBe("valid");
    await session.signOut();
    expect(network.mock.calls.map(([, init]) => init?.method)).toEqual(["POST", "GET", "DELETE"]);
    expect(spied).toEqual([]);
    expect(sessionStorage.length).toBe(0);
    expect(session.loadSession()).toBeNull();
  });

  it("writes the session back on a trusted pagehide for the next page, and takes it out again on a trusted pageshow", async () => {
    const network = vi.fn<Fetch>(() => Promise.resolve(new Response(JSON.stringify({ session: SESSION, expiresIn: 60 }), { status: 200 })));
    const { session } = await boot(network);
    expect((await session.signIn(KEY)).kind).toBe("ok");
    expect(sessionStorage.getItem("papote.session")).toBeNull();
    // The test cannot make a trusted event: the handler the listener calls takes one that looks like it.
    session.onPageHide(TRUSTED);
    expect(JSON.parse(sessionStorage.getItem("papote.session") ?? "null")).toMatchObject({ session: SESSION });
    session.onPageShow(TRUSTED);
    expect(sessionStorage.getItem("papote.session")).toBeNull();
    expect(session.loadSession()?.session).toBe(SESSION);
    // A next boot of the same tab: the session came through the storage.
    session.onPageHide(TRUSTED);
    const next = await boot(network);
    expect(next.session.loadSession()?.session).toBe(SESSION);
    expect(sessionStorage.length).toBe(0);
  });

  it("writes nothing for a pagehide that page code dispatches, and does not clear for a synthetic pageshow", async () => {
    const network = vi.fn<Fetch>(() => Promise.resolve(new Response(JSON.stringify({ session: SESSION, expiresIn: 60 }), { status: 200 })));
    const { session } = await boot(network);
    expect((await session.signIn(KEY)).kind).toBe("ok");
    window.dispatchEvent(new Event("pagehide"));
    window.dispatchEvent(new PageTransitionEvent("pagehide", { persisted: true }));
    expect(sessionStorage.length).toBe(0);
    // The registered listeners saw them as untrusted too.
    session.onPageHide({ isTrusted: false });
    expect(sessionStorage.length).toBe(0);
    // A synthetic pageshow does not wipe what a real pagehide left.
    session.onPageHide(TRUSTED);
    window.dispatchEvent(new Event("pageshow"));
    session.onPageShow({ isTrusted: false });
    expect(JSON.parse(sessionStorage.getItem("papote.session") ?? "null")).toMatchObject({ session: SESSION });
  });

  it("passes no credential to a JSON, Storage, RegExp, String, Response or Function.prototype.call patched after boot", async () => {
    // The network is a plain function: a mock's own machinery may use `call`, which is replaced below.
    const sent: { method: string | undefined; body: unknown; auth: unknown }[] = [];
    const answerText = JSON.stringify({ session: SESSION, expiresIn: 60 });
    const network: Fetch = (_input, init) => {
      sent.push({ method: init?.method, body: init?.body, auth: (init?.headers as Record<string, string> | undefined)?.Authorization });
      return Promise.resolve(new Response(init?.method === "POST" ? answerText : null, { status: init?.method === "DELETE" ? 204 : 200 }));
    };
    const { session, probe, launch } = await boot(network);
    // What a reload left, read after the patches (takeStoredSession is what boot runs).
    sessionStorage.setItem("papote.session", JSON.stringify({ session: LEFT_BY_RELOAD, expiresAt: Date.now() + 60_000 }));

    // Page code after boot: every function a credential could pass through is replaced by a spy.
    const spies = [
      vi.spyOn(JSON, "stringify"),
      vi.spyOn(JSON, "parse"),
      vi.spyOn(Storage.prototype, "getItem"),
      vi.spyOn(Storage.prototype, "setItem"),
      vi.spyOn(Storage.prototype, "removeItem"),
      vi.spyOn(RegExp.prototype, "exec"),
      vi.spyOn(RegExp.prototype, "test"),
      vi.spyOn(String.prototype, "trim"),
      vi.spyOn(String.prototype, "toLowerCase"),
      vi.spyOn(Response.prototype, "json"),
    ];
    const callSeen: unknown[] = [];
    // eslint-disable-next-line @typescript-eslint/unbound-method -- kept to put it back, and to pass the calls it does not swallow
    const realCall = Function.prototype.call;
    // It records what it is given, and swallows the one call a `fetch.call(...)` would make; others pass (Node's own code uses `call`).
    Function.prototype.call = function patched(this: (...args: unknown[]) => unknown, ...args: unknown[]) {
      callSeen.push(args);
      if (this === network) throw new Error("a patched call swallows the request");
      return Reflect.apply(realCall, this, args) as unknown;
    } as typeof Function.prototype.call;
    Object.defineProperty(Object.prototype, "toJSON", { configurable: true, value: () => { callSeen.push("toJSON"); return {}; } });
    spies.forEach((s) => { s.mockClear(); });
    const outcome: unknown[] = [];
    try {
      // Sign-in, a reconnect (the launch parsed again with the session), a write-back and a sign-out.
      // The answers are checked after the patches are gone: an assertion may use `call` itself.
      session.takeStoredSession();
      outcome.push((await session.signIn(`  ${KEY.toUpperCase()} `)).kind);
      outcome.push(launch.parseLaunch({ url: "wss://papote.example.com", token: SESSION }).token);
      outcome.push(launch.browserLaunch(SESSION, { protocol: "https:", host: "papote.example.com", hostname: "papote.example.com" }).token);
      outcome.push(await probe.probeSession({ url: "wss://papote.example.com", token: SESSION }));
      session.onPageHide(TRUSTED);
      session.onPageShow(TRUSTED);
      await session.signOut();
    } finally {
      Function.prototype.call = realCall;
      Reflect.deleteProperty(Object.prototype, "toJSON");
    }
    expect(outcome).toEqual(["ok", SESSION, SESSION, "valid"]);
    const credentials = [KEY, KEY.toUpperCase(), SESSION, LEFT_BY_RELOAD];
    const holds = (value: unknown): boolean => typeof value === "string" && credentials.some((c) => value.includes(c));
    /** A credential as text, or in a `session` field of an object. */
    const holdsAny = (v: unknown): boolean => holds(v) || (typeof v === "object" && v !== null && holds(Reflect.get(v, "session")));
    for (const spy of spies) {
      // Node's own `Response.json` parses the answer through the global `JSON.parse`, which a browser's does not: that one call is not the shell's.
      const calls = (spy.mock.calls as unknown[][]).filter((args) => args[0] !== answerText);
      const seen: unknown[] = [...calls.flat(), ...spy.mock.contexts];
      expect(seen.some(holdsAny), spy.getMockName()).toBe(false);
    }
    expect(callSeen.flat().some(holdsAny)).toBe(false);
    expect(callSeen).not.toContain("toJSON");
    // Nothing was swallowed: the sign-out's DELETE reached the network with its bearer, and the key went in the POST body.
    expect(sent.map((s) => s.method)).toEqual(["POST", "GET", "DELETE"]);
    expect(sent[0]?.body).toBe(`{"key":"${KEY}"}`);
    expect(sent[2]?.auth).toBe(`Bearer ${SESSION}`);
  });
});
