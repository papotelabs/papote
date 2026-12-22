// @vitest-environment jsdom
// A page-view-like script that runs after boot (a power plugin's page view shares the window with
// the shell): it patches `fetch` and reads `sessionStorage`, and finds neither the access key, nor
// the session, nor a request of the shell. The modules are loaded fresh, after a recording `fetch`
// stands for the browser's own, as at boot (api/guard.ts takes it then).

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const KEY = "ab".repeat(32);
const SESSION = "cd".repeat(32);
const LEFT_BY_RELOAD = "ef".repeat(32);

type Fetch = (input: string, init?: RequestInit) => Promise<Response>;

/** The shell's modules, evaluated after `boot` took the place of the browser's `fetch`. */
async function boot(bootFetch: Fetch) {
  vi.resetModules();
  vi.stubGlobal("fetch", bootFetch);
  const session = await import("../src/api/session");
  const probe = await import("../src/api/sessionProbe");
  return { session, probe };
}

beforeEach(() => {
  sessionStorage.clear();
});

afterEach(() => {
  vi.unstubAllGlobals();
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

  it("writes the session back on pagehide for the next page, and takes it out again on pageshow", async () => {
    const network = vi.fn<Fetch>(() => Promise.resolve(new Response(JSON.stringify({ session: SESSION, expiresIn: 60 }), { status: 200 })));
    const { session } = await boot(network);
    expect((await session.signIn(KEY)).kind).toBe("ok");
    expect(sessionStorage.getItem("papote.session")).toBeNull();
    window.dispatchEvent(new Event("pagehide"));
    expect(JSON.parse(sessionStorage.getItem("papote.session") ?? "null")).toMatchObject({ session: SESSION });
    window.dispatchEvent(new Event("pageshow"));
    expect(sessionStorage.getItem("papote.session")).toBeNull();
    expect(session.loadSession()?.session).toBe(SESSION);
    // A next boot of the same tab: the session came through the storage.
    window.dispatchEvent(new Event("pagehide"));
    const next = await boot(network);
    expect(next.session.loadSession()?.session).toBe(SESSION);
    expect(sessionStorage.length).toBe(0);
  });
});
