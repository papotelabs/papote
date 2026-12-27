// api/session.ts against a hostile server (what it answers to the sign-in), a hostile tab (what it
// finds in sessionStorage) and a leaky shell (where the key and the session could end up).
// session.test.ts has the plain cases.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { SESSION_PATH, SESSION_STORAGE_KEY, clearSession, loadSession, signIn, signOut, takeStoredSession, type SessionDeps } from "../src/api/session";

const KEY = "ab".repeat(32);
const SESSION = "cd".repeat(32);
const NOW = 1_000_000;

type Store = Pick<Storage, "getItem" | "setItem" | "removeItem"> & { data: Map<string, string> };

function memory(): Store {
  const data = new Map<string, string>();
  return {
    data,
    getItem: (k) => data.get(k) ?? null,
    setItem: (k, v) => { data.set(k, v); },
    removeItem: (k) => { data.delete(k); },
  };
}

const answer = (status: number, body?: string): Response => new Response(body ?? null, { status });
const ok = (body: unknown = { session: SESSION, expiresIn: 60 }): Response => answer(200, typeof body === "string" ? body : JSON.stringify(body));
const fetchOf = (response: Response | Error) => vi.fn<typeof fetch>(() => (response instanceof Error ? Promise.reject(response) : Promise.resolve(response)));

function deps(over: Partial<SessionDeps> = {}) {
  const store = memory();
  return { d: { store, now: () => NOW, place: { protocol: "https:", hostname: "papote.example.com" }, ...over } as SessionDeps, store };
}

beforeEach(() => {
  clearSession({ store: memory() });
});

describe("what sessionStorage may hold", () => {
  it("reads only the two fields it knows, from a tampered entry with prototype keys and a huge pad", () => {
    const { d, store } = deps();
    const entry = `{"__proto__":{"session":"${SESSION}","expiresAt":${String(NOW + 9)}},"session":"${SESSION}","expiresAt":${String(NOW + 9)},"constructor":{"x":1},"pad":"${"x".repeat(5_000_000)}"}`;
    store.setItem(SESSION_STORAGE_KEY, entry);
    takeStoredSession(d);
    const loaded = loadSession(d);
    expect(loaded).toEqual({ session: SESSION, expiresAt: NOW + 9 });
    expect(Object.keys(loaded ?? {}).sort()).toEqual(["expiresAt", "session"]);
    expect(({} as Record<string, unknown>).session).toBeUndefined();
  });

  it("takes a session written only under __proto__ for none, and clears it", () => {
    const { d, store } = deps();
    store.setItem(SESSION_STORAGE_KEY, `{"__proto__":{"session":"${SESSION}","expiresAt":${String(NOW + 9)}}}`);
    takeStoredSession(d);
    expect(loadSession(d)).toBeNull();
    expect(store.data.size).toBe(0);
  });

  it("refuses every wrong shape of session and expiry, and clears the entry each time", () => {
    const { d, store } = deps();
    const live = NOW + 1000;
    const bad = [
      `{"session":"${SESSION}\\n","expiresAt":${String(live)}}`, `{"session":"${SESSION.slice(0, 31)}","expiresAt":${String(live)}}`, `{"session":"${SESSION}${"0".repeat(65)}","expiresAt":${String(live)}}`,
      `{"session":" ${SESSION}","expiresAt":${String(live)}}`, `{"session":"${"\uff10".repeat(64)}","expiresAt":${String(live)}}`, `{"session":["${SESSION}"],"expiresAt":${String(live)}}`,
      `{"session":{"toString":1},"expiresAt":${String(live)}}`, `{"session":"${SESSION}","expiresAt":1e999}`, `{"session":"${SESSION}","expiresAt":-1e999}`,
      `{"session":"${SESSION}","expiresAt":null}`, `{"session":"${SESSION}","expiresAt":"${String(live)}"}`, `{"session":"${SESSION}","expiresAt":[${String(live)}]}`,
      `{"session":"${SESSION}","expiresAt":true}`, `"${SESSION}"`, SESSION, "", "{", "[]", "0", "true",
    ];
    for (const [i, text] of bad.entries()) {
      store.setItem(SESSION_STORAGE_KEY, text);
      takeStoredSession(d);
      expect(loadSession(d), `${String(i)}: ${text.slice(0, 120)}`).toBeNull();
      expect(store.data.size, text.slice(0, 80)).toBe(0);
    }
  });

  it("treats a session that ends exactly now, or in the past, as ended", () => {
    const { d, store } = deps();
    for (const expiresAt of [NOW, NOW - 1, 0, -5]) {
      store.setItem(SESSION_STORAGE_KEY, JSON.stringify({ session: SESSION, expiresAt }));
      takeStoredSession(d);
      expect(loadSession(d), String(expiresAt)).toBeNull();
    }
  });
});

describe("what a hostile server answers to the sign-in", () => {
  it("keeps only the session and its end, even when the answer echoes the key or carries extra fields", async () => {
    const { d, store } = deps({ fetch: fetchOf(ok(`{"session":"${SESSION}","expiresIn":60,"key":"${KEY}","admin":true,"__proto__":{"polluted":1},"constructor":{"prototype":{"polluted":1}}}`)) });
    const result = await signIn(KEY, d);
    expect(result).toEqual({ kind: "ok", session: { session: SESSION, expiresAt: NOW + 60_000 } });
    expect(loadSession(d)).toEqual({ session: SESSION, expiresAt: NOW + 60_000 });
    expect(({} as Record<string, unknown>).polluted).toBeUndefined();
    // Kept in memory only: the storage holds nothing while the page runs.
    expect(store.data.size).toBe(0);
  });

  it("refuses a session that is not 32 to 128 lowercase hex, however close", async () => {
    for (const session of [SESSION.toUpperCase(), `${SESSION}\n`, ` ${SESSION}`, SESSION.slice(0, 31), "a".repeat(129), `${SESSION.slice(0, 63)}g`, "\uff10".repeat(64), "", `token.${SESSION}`, 7, null, [SESSION], { s: SESSION }]) {
      const { d, store } = deps({ fetch: fetchOf(ok({ session, expiresIn: 60 })) });
      expect(await signIn(KEY, d), JSON.stringify(session)).toEqual({ kind: "unexpected" });
      expect(store.data.size).toBe(0);
    }
  });

  it("refuses a lifetime that is not a positive finite number, and caps a huge one", async () => {
    for (const body of [
      `{"session":"${SESSION}","expiresIn":1e999}`, `{"session":"${SESSION}","expiresIn":-1e999}`, `{"session":"${SESSION}","expiresIn":0}`, `{"session":"${SESSION}","expiresIn":-0}`,
      `{"session":"${SESSION}","expiresIn":null}`, `{"session":"${SESSION}","expiresIn":"60"}`, `{"session":"${SESSION}","expiresIn":[60]}`, `{"session":"${SESSION}","expiresIn":{"valueOf":60}}`,
      `{"session":"${SESSION}","expiresIn":true}`,
    ]) {
      const { d, store } = deps({ fetch: fetchOf(ok(body)) });
      expect(await signIn(KEY, d), body).toEqual({ kind: "unexpected" });
      expect(store.data.size).toBe(0);
    }
    const huge = await signIn(KEY, deps({ fetch: fetchOf(ok(`{"session":"${SESSION}","expiresIn":1.7e308}`)) }).d);
    expect(huge.kind === "ok" && huge.session.expiresAt).toBe(NOW + 7 * 24 * 3600 * 1000);
  });

  it("is unexpected, and keeps nothing, for an HTML page, a redirect status, an empty 200 and a non-JSON body", async () => {
    for (const response of [
      ok("<!doctype html><title>Sign in with SSO</title><script>location='https://evil.example'</script>"), answer(301), answer(302, "Moved"), answer(307), answer(308), answer(200), answer(201, `{"session":"${SESSION}","expiresIn":60}`),
      answer(204), answer(500, "<h1>oops</h1>"), answer(503), answer(407), ok("   "), ok("\u0000"), ok("NaN"), ok("[{}]"), ok('"just a string"'),
    ]) {
      const { d, store } = deps({ fetch: fetchOf(response) });
      expect((await signIn(KEY, d)).kind, String(response.status)).toBe("unexpected");
      expect(store.data.size).toBe(0);
    }
  });

  it("says unreachable, never throws, and keeps nothing when the request is refused (a redirect with redirect: error rejects), aborted or times out", async () => {
    for (const error of [new TypeError("Failed to fetch"), new DOMException("aborted", "AbortError"), new DOMException("late", "TimeoutError"), new Error("x")]) {
      const { d, store } = deps({ fetch: fetchOf(error) });
      expect(await signIn(KEY, d), error.name).toEqual({ kind: "unreachable" });
      expect(store.data.size).toBe(0);
    }
  });

  it("says unexpected when the body cannot be read", async () => {
    const broken = { status: 200, json: () => Promise.reject(new TypeError("body stream failed")) } as unknown as Response;
    expect((await signIn(KEY, deps({ fetch: fetchOf(broken) }).d)).kind).toBe("unexpected");
  });
});

describe("where the key and the session go", () => {
  it("sends the key once, in the body of one same-origin POST that follows no redirect, takes no cookie and is never cached", async () => {
    const f = fetchOf(ok());
    await signIn(KEY, deps({ fetch: f }).d);
    expect(f).toHaveBeenCalledOnce();
    const [url, init] = f.mock.calls[0] ?? [];
    expect(url).toBe(SESSION_PATH);
    expect(typeof url === "string" && url.startsWith("/") && !url.startsWith("//")).toBe(true);
    expect(init).toMatchObject({ method: "POST", credentials: "omit", cache: "no-store", redirect: "error", referrerPolicy: "no-referrer" });
    expect(init?.signal).toBeInstanceOf(AbortSignal);
    expect(Object.keys(init?.headers ?? {})).toEqual(["Content-Type"]);
    expect(init?.mode).toBeUndefined();
    const everythingButBody = JSON.stringify({ url, ...init, body: undefined, signal: undefined });
    expect(everythingButBody).not.toContain(KEY);
  });

  it("sends the session only as the bearer of one same-origin DELETE with no body, no redirect, no cookie, no cache", async () => {
    const f = fetchOf(answer(204));
    const { d, store } = deps({ fetch: f });
    store.setItem(SESSION_STORAGE_KEY, JSON.stringify({ session: SESSION, expiresAt: NOW + 5000 }));
    takeStoredSession(d);
    await signOut(d);
    const [url, init] = f.mock.calls[0] ?? [];
    expect(url).toBe(SESSION_PATH);
    expect(init).toMatchObject({ method: "DELETE", credentials: "omit", cache: "no-store", redirect: "error", referrerPolicy: "no-referrer", headers: { Authorization: `Bearer ${SESSION}` } });
    expect(init?.body).toBeUndefined();
    expect(init?.signal).toBeInstanceOf(AbortSignal);
    expect(JSON.stringify({ url, ...init, headers: undefined, signal: undefined })).not.toContain(SESSION);
  });

  it("leaves the key in no storage, no cookie and no result after a sign-in (and a wrong one)", async () => {
    const local = memory();
    const session = memory();
    const jar: string[] = [];
    vi.stubGlobal("localStorage", local);
    vi.stubGlobal("sessionStorage", session);
    vi.stubGlobal("document", { get cookie() { return jar.join("; "); }, set cookie(v: string) { jar.push(v); } });
    try {
      for (const response of [ok(), answer(401), answer(429), answer(500)]) {
        const result = await signIn(KEY, { now: () => NOW, fetch: fetchOf(response) });
        expect(JSON.stringify(result)).not.toContain(KEY);
        expect([...local.data.entries(), ...session.data.entries()].flat().join("\n")).not.toContain(KEY);
        expect(jar).toEqual([]);
      }
      // The session is in memory, not in the tab's storage, while the page runs.
      expect(session.data.has(SESSION_STORAGE_KEY)).toBe(false);
      expect(local.data.size).toBe(0);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("does not spend a request on a key that cannot be one, nor leak it into the answer", async () => {
    const f = fetchOf(ok());
    const secretish = "Z".repeat(40);
    const result = await signIn(secretish, deps({ fetch: f }).d);
    expect(result).toEqual({ kind: "wrong-key" });
    expect(f).not.toHaveBeenCalled();
  });
});

describe("signing out", () => {
  it("forgets the session once the server answered, and still does when the DELETE fails in any way", async () => {
    let release: (r: Response) => void = () => undefined;
    const slow = vi.fn<typeof fetch>(() => new Promise<Response>((resolve) => { release = resolve; }));
    const { d, store } = deps({ fetch: slow });
    store.setItem(SESSION_STORAGE_KEY, JSON.stringify({ session: SESSION, expiresAt: NOW + 5000 }));
    takeStoredSession(d);
    const pending = signOut(d);
    // The request is out with the session as its bearer; it is forgotten when the request ends.
    expect(loadSession(d)?.session).toBe(SESSION);
    release(answer(500));
    await pending;
    expect(loadSession(d)).toBeNull();
    expect(store.data.size).toBe(0);
    for (const response of [answer(401), answer(500), answer(302), new TypeError("offline"), new DOMException("late", "TimeoutError")]) {
      const s = deps({ fetch: fetchOf(response) });
      s.store.setItem(SESSION_STORAGE_KEY, JSON.stringify({ session: SESSION, expiresAt: NOW + 5000 }));
      takeStoredSession(s.d);
      // Never a throw: only a 401 (already over there) says the session ended on the server.
      await expect(signOut(s.d)).resolves.toBe(response instanceof Response && response.status === 401 ? "ended" : "unreachable");
      expect(loadSession(s.d)).toBeNull();
      expect(s.store.data.size).toBe(0);
    }
  });

  it("forgets a session held in memory (storage refused writes) as well", async () => {
    const refusing = { getItem: () => null, setItem: () => { throw new Error("quota"); }, removeItem: () => undefined };
    const d: SessionDeps = { store: refusing, now: () => NOW, place: { protocol: "https:", hostname: "papote.example.com" }, fetch: fetchOf(ok()) };
    await signIn(KEY, d);
    expect(loadSession(d)?.session).toBe(SESSION);
    const del = fetchOf(answer(204));
    await signOut({ ...d, fetch: del });
    expect(loadSession(d)).toBeNull();
    expect(del).toHaveBeenCalledOnce();
  });

  it("does not call the server for a session that is already over, nor with a malformed one", async () => {
    const f = fetchOf(answer(204));
    const { d, store } = deps({ fetch: f });
    for (const text of [JSON.stringify({ session: SESSION, expiresAt: NOW - 1 }), "{", `{"session":"x\\r\\nHost: evil","expiresAt":${String(NOW + 9)}}`]) {
      store.setItem(SESSION_STORAGE_KEY, text);
      takeStoredSession(d);
      await signOut(d);
    }
    expect(f).not.toHaveBeenCalled();
  });

  // A storage that reads but cannot delete: clearSession blanks the entry and remembers it cleared.
  it("is signed out even when the storage refuses to remove the entry", async () => {
    const data = new Map<string, string>([[SESSION_STORAGE_KEY, JSON.stringify({ session: SESSION, expiresAt: NOW + 5000 })]]);
    const stubborn = { getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => { data.set(k, v); }, removeItem: () => { throw new Error("denied"); } };
    const d: SessionDeps = { store: stubborn, now: () => NOW, fetch: fetchOf(answer(204)) };
    takeStoredSession(d);
    await signOut(d);
    expect(loadSession(d)).toBeNull();
  });
});
