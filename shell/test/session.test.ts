// The browser's session (api/session.ts): what is kept and where, expiry, and each way a sign-in
// can end (fetch mocked): 200, 401, 429, a network error, a malformed answer.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { SESSION_PATH, SESSION_STORAGE_KEY, clearSession, hideSessionFromStorage, loadSession, signIn, signOut, takeStoredSession, writeSessionBack, type SessionDeps } from "../src/api/session";

const KEY = "ab".repeat(32);
const SESSION = "cd".repeat(32);
const NOW = 1_000_000;
/** A page served over https: the only kind a key is typed on (apart from this machine). */
const HTTPS = { protocol: "https:", hostname: "papote.example.com" };

/** An in-memory Storage. */
function memory(): Pick<Storage, "getItem" | "setItem" | "removeItem"> & { data: Map<string, string> } {
  const data = new Map<string, string>();
  return {
    data,
    getItem: (k) => data.get(k) ?? null,
    setItem: (k, v) => { data.set(k, v); },
    removeItem: (k) => { data.delete(k); },
  };
}

function answer(status: number, body?: unknown): Response {
  return new Response(body === undefined ? null : typeof body === "string" ? body : JSON.stringify(body), { status });
}

function deps(over: Partial<SessionDeps> = {}) {
  const store = memory();
  const d: SessionDeps = { store, now: () => NOW, place: HTTPS, ...over };
  return { d, store };
}

beforeEach(() => {
  clearSession({ store: memory() });
});

describe("loadSession", () => {
  it("is null with nothing saved", () => {
    expect(loadSession(deps().d)).toBeNull();
  });

  it("takes a live session out of the storage into memory, and drops an expired or malformed one", () => {
    const { d, store } = deps();
    store.setItem(SESSION_STORAGE_KEY, JSON.stringify({ session: SESSION, expiresAt: NOW + 1000 }));
    takeStoredSession(d);
    expect(store.data.size).toBe(0);
    expect(loadSession(d)).toEqual({ session: SESSION, expiresAt: NOW + 1000 });
    clearSession(d);
    store.setItem(SESSION_STORAGE_KEY, JSON.stringify({ session: SESSION, expiresAt: NOW }));
    takeStoredSession(d);
    expect(loadSession(d)).toBeNull();
    expect(store.data.has(SESSION_STORAGE_KEY)).toBe(false);
    for (const bad of ["not json", "null", "[]", JSON.stringify({ session: "short", expiresAt: NOW + 1 }), JSON.stringify({ session: SESSION.toUpperCase(), expiresAt: NOW + 1 }), JSON.stringify({ session: SESSION, expiresAt: "soon" }), JSON.stringify({ session: SESSION })]) {
      store.setItem(SESSION_STORAGE_KEY, bad);
      takeStoredSession(d);
      expect(loadSession(d), bad).toBeNull();
      expect(store.data.has(SESSION_STORAGE_KEY), bad).toBe(false);
    }
  });

  it("survives a storage that throws", () => {
    const broken = { getItem: () => { throw new Error("denied"); }, setItem: () => { throw new Error("denied"); }, removeItem: () => { throw new Error("denied"); } };
    expect(() => { takeStoredSession({ store: broken, now: () => NOW }); }).not.toThrow();
    expect(loadSession({ store: broken, now: () => NOW })).toBeNull();
    expect(() => { clearSession({ store: broken }); }).not.toThrow();
    expect(() => { writeSessionBack({ store: broken }); }).not.toThrow();
  });

  it("clears an expired session held in memory when it is read", async () => {
    const { d } = deps({ fetch: vi.fn<typeof fetch>(() => Promise.resolve(answer(200, { session: SESSION, expiresIn: 10 }))) });
    await signIn(KEY, d);
    expect(loadSession(d)).not.toBeNull();
    expect(loadSession({ ...d, now: () => NOW + 10_000 })).toBeNull();
    expect(loadSession(d)).toBeNull();
  });
});

describe("the page's hand-over (pagehide and pageshow)", () => {
  it("leaves the session in the storage while the page goes away, and takes it out when it is shown again", async () => {
    const { d, store } = deps({ fetch: vi.fn<typeof fetch>(() => Promise.resolve(answer(200, { session: SESSION, expiresIn: 60 }))) });
    await signIn(KEY, d);
    expect(store.data.size).toBe(0);
    writeSessionBack(d);
    expect(JSON.parse(store.getItem(SESSION_STORAGE_KEY) ?? "null")).toEqual({ session: SESSION, expiresAt: NOW + 60_000 });
    hideSessionFromStorage(d);
    expect(store.data.size).toBe(0);
    expect(loadSession(d)?.session).toBe(SESSION);
    // The next page: it takes the session from the storage.
    writeSessionBack(d);
    clearSession({ store: memory() });
    takeStoredSession(d);
    expect(loadSession(d)?.session).toBe(SESSION);
  });

  it("writes nothing back when there is no session, and erases a stale entry", () => {
    const { d, store } = deps();
    store.setItem(SESSION_STORAGE_KEY, "stale");
    writeSessionBack(d);
    expect(store.data.size).toBe(0);
  });
});

describe("signIn", () => {
  const fetchOf = (response: Response | Error) => vi.fn<typeof fetch>(() => (response instanceof Error ? Promise.reject(response) : Promise.resolve(response)));

  it("posts the key to the page's own /papote/session without cookies, and keeps the session, not the key", async () => {
    const f = fetchOf(answer(200, { session: SESSION, expiresIn: 43200 }));
    const { d, store } = deps({ fetch: f });
    const result = await signIn(`  ${KEY}\n`, d);
    expect(result).toEqual({ kind: "ok", session: { session: SESSION, expiresAt: NOW + 43200 * 1000 } });
    const [url, init] = f.mock.calls[0] ?? [];
    expect(url).toBe(SESSION_PATH);
    expect(init).toMatchObject({ method: "POST", credentials: "omit", referrerPolicy: "no-referrer", redirect: "error", headers: { "Content-Type": "application/json" } });
    expect(JSON.parse(typeof init?.body === "string" ? init.body : "null")).toEqual({ key: KEY });
    // In memory only while the page runs: the storage holds neither the session nor the key.
    expect(store.data.size).toBe(0);
    expect(loadSession(d)?.session).toBe(SESSION);
  });

  it("sends the key trimmed and lowercased", async () => {
    const f = fetchOf(answer(200, { session: SESSION, expiresIn: 60 }));
    expect((await signIn(`  ${KEY.toUpperCase()} \n`, deps({ fetch: f }).d)).kind).toBe("ok");
    const [, init] = f.mock.calls[0] ?? [];
    expect(JSON.parse(typeof init?.body === "string" ? init.body : "null")).toEqual({ key: KEY });
  });

  it("caps a lifetime that is not believable", async () => {
    const { d } = deps({ fetch: fetchOf(answer(200, { session: SESSION, expiresIn: 10 ** 12 })) });
    const result = await signIn(KEY, d);
    expect(result.kind === "ok" && result.session.expiresAt).toBe(NOW + 7 * 24 * 3600 * 1000);
  });

  it("is a wrong key on 401, and keeps nothing", async () => {
    const { d, store } = deps({ fetch: fetchOf(answer(401)) });
    expect(await signIn(KEY, d)).toEqual({ kind: "wrong-key" });
    expect(store.data.size).toBe(0);
  });

  it("says too many attempts on 429", async () => {
    expect(await signIn(KEY, deps({ fetch: fetchOf(answer(429)) }).d)).toEqual({ kind: "too-many" });
  });

  it("says unreachable on a network error", async () => {
    expect(await signIn(KEY, deps({ fetch: fetchOf(new TypeError("Failed to fetch")) }).d)).toEqual({ kind: "unreachable" });
  });

  it("says unexpected on another status or a malformed 200", async () => {
    for (const response of [answer(500), answer(403), answer(404), answer(200, "{not json"), answer(200, ""), answer(200, { session: "short", expiresIn: 5 }), answer(200, { session: SESSION }), answer(200, { session: SESSION, expiresIn: -1 }), answer(200, { session: SESSION, expiresIn: "12h" }), answer(200, "null"), answer(200, [])]) {
      const { d, store } = deps({ fetch: fetchOf(response) });
      expect(await signIn(KEY, d)).toEqual({ kind: "unexpected" });
      expect(store.data.size).toBe(0);
    }
  });

  it("refuses a key that cannot be one without a request", async () => {
    const f = fetchOf(answer(200, { session: SESSION, expiresIn: 5 }));
    for (const key of ["", "   ", "abc", "Z".repeat(64), `${KEY}x`, "a".repeat(129), `${KEY}\n${KEY}`]) {
      expect(await signIn(key, deps({ fetch: f }).d), key).toEqual({ kind: "wrong-key" });
    }
    expect(f).not.toHaveBeenCalled();
  });

  it("keeps the session in memory when the storage refuses writes", async () => {
    const refusing = { getItem: () => null, setItem: () => { throw new Error("quota"); }, removeItem: () => undefined };
    const d: SessionDeps = { store: refusing, now: () => NOW, place: HTTPS, fetch: fetchOf(answer(200, { session: SESSION, expiresIn: 60 })) };
    expect((await signIn(KEY, d)).kind).toBe("ok");
    expect(loadSession(d)?.session).toBe(SESSION);
  });
});

describe("signOut", () => {
  it("forgets the session, then ends it on the server with the bearer", async () => {
    const f = vi.fn<typeof fetch>(() => Promise.resolve(answer(204)));
    const { d, store } = deps({ fetch: f });
    store.setItem(SESSION_STORAGE_KEY, JSON.stringify({ session: SESSION, expiresAt: NOW + 5000 }));
    takeStoredSession(d);
    expect(await signOut(d)).toBe("ended");
    expect(loadSession(d)).toBeNull();
    expect(store.data.size).toBe(0);
    const [url, init] = f.mock.calls[0] ?? [];
    expect(url).toBe(SESSION_PATH);
    expect(init).toMatchObject({ method: "DELETE", credentials: "omit", headers: { Authorization: `Bearer ${SESSION}` } });
  });

  it("still signs out when the server cannot be reached, says so, and sends nothing without a session", async () => {
    const down = vi.fn<typeof fetch>(() => Promise.reject(new TypeError("offline")));
    const { d, store } = deps({ fetch: down });
    store.setItem(SESSION_STORAGE_KEY, JSON.stringify({ session: SESSION, expiresAt: NOW + 5000 }));
    takeStoredSession(d);
    expect(await signOut(d)).toBe("unreachable");
    expect(loadSession(d)).toBeNull();
    down.mockClear();
    // No session: nothing is left to end on the server.
    expect(await signOut(d)).toBe("ended");
    expect(down).not.toHaveBeenCalled();
  });

  // 401: the session was already over there. 429 and 500: the server did not say what became of it.
  // 200: not the 204 the contract gives.
  it.each([[401, "ended"], [429, "unreachable"], [500, "unreachable"], [200, "unreachable"]] as const)("reads a %i as %s, and forgets the session here either way", async (status, result) => {
    const { d, store } = deps({ fetch: () => Promise.resolve(answer(status)) });
    store.setItem(SESSION_STORAGE_KEY, JSON.stringify({ session: SESSION, expiresAt: NOW + 5000 }));
    takeStoredSession(d);
    expect(await signOut(d)).toBe(result);
    expect(loadSession(d)).toBeNull();
  });
});
