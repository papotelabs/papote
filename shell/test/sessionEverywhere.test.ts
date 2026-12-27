// Sign out everywhere and the 429's wait (api/session.ts, state/browserAuth.ts): the request, what
// each answer comes to, and that this tab is signed out whatever the server said.

import { beforeEach, describe, expect, it, vi } from "vitest";
import { NOT_REACHED_NOTE_KEY, signOutEverywhereAndReload, takeNotReachedNote, type AuthPage } from "../src/state/browserAuth";
import { SESSIONS_PATH, SESSION_PATH, clearSession, loadSession, signIn, signOutEverywhere, type SessionDeps } from "../src/api/session";

const KEY = ["ab", "cd"].join("").repeat(16);
const SESSION = ["cd", "ef"].join("").repeat(16);
const NOW = 1_000_000;
const HTTPS = { protocol: "https:", hostname: "papote.example.com" };

function memory(): Pick<Storage, "getItem" | "setItem" | "removeItem"> & { data: Map<string, string> } {
  const data = new Map<string, string>();
  return { data, getItem: (k) => data.get(k) ?? null, setItem: (k, v) => { data.set(k, v); }, removeItem: (k) => { data.delete(k); } };
}

const answer = (status: number, headers?: Record<string, string>): Response => new Response(null, { status, ...(headers ? { headers } : {}) });

/** Signed in with `SESSION`, then the deps whose `fetch` is `send`. */
async function signedIn(send: (input: string, init?: RequestInit) => Promise<Response>): Promise<SessionDeps> {
  const store = memory();
  const login = await signIn(KEY, {
    store,
    now: () => NOW,
    place: HTTPS,
    fetch: () => Promise.resolve(new Response(JSON.stringify({ session: SESSION, expiresIn: 3600 }), { status: 200 })),
  });
  expect(login.kind).toBe("ok");
  return { store, now: () => NOW, place: HTTPS, fetch: send };
}

beforeEach(() => {
  clearSession({ store: memory() });
});

describe("signOutEverywhere", () => {
  it("sends DELETE /papote/sessions with the bearer, no cookies, and forgets the session on a 204", async () => {
    const send = vi.fn(() => Promise.resolve(answer(204)));
    const d = await signedIn(send);
    expect(await signOutEverywhere(d)).toBe("ended");
    const [path, init] = send.mock.calls[0] as unknown as [string, RequestInit];
    expect(path).toBe(SESSIONS_PATH);
    expect(path).not.toBe(SESSION_PATH);
    expect(init).toMatchObject({ method: "DELETE", credentials: "omit", cache: "no-store", redirect: "error", referrerPolicy: "no-referrer" });
    expect((init.headers as Record<string, string>).Authorization).toBe(`Bearer ${SESSION}`);
    expect(loadSession(d)).toBeNull();
  });

  it.each([
    ["a 401 (the session had died)", () => Promise.resolve(answer(401))],
    ["a 500", () => Promise.resolve(answer(500))],
    ["a 200 that is not the 204 the contract gives", () => Promise.resolve(answer(200))],
    ["no answer", () => Promise.reject(new TypeError("Failed to fetch"))],
  ])("says unreachable on %s, and still forgets the session", async (_name, send) => {
    const d = await signedIn(send);
    expect(await signOutEverywhere(d)).toBe("unreachable");
    expect(loadSession(d)).toBeNull();
  });

  it("sends nothing without a session", async () => {
    const send = vi.fn(() => Promise.resolve(answer(204)));
    expect(await signOutEverywhere({ store: memory(), now: () => NOW, place: HTTPS, fetch: send })).toBe("unreachable");
    expect(send).not.toHaveBeenCalled();
  });
});

describe("the wait a 429 asks for", () => {
  const tooMany = async (headers?: Record<string, string>) => signIn(KEY, { store: memory(), now: () => NOW, place: HTTPS, fetch: () => Promise.resolve(answer(429, headers)) });

  it("is returned when Retry-After is a whole number of seconds", async () => {
    expect(await tooMany({ "Retry-After": "42" })).toEqual({ kind: "too-many", retryAfterS: 42 });
    expect(await tooMany({ "Retry-After": "999999" })).toEqual({ kind: "too-many", retryAfterS: 3600 });
  });

  it.each(["", "0", "-5", "1.5", "soon", "Wed, 21 Oct 2026 07:28:00 GMT", "12345678", "1e3", "0x10"])("is ignored for %j", async (value) => {
    expect(await tooMany(value === "" ? undefined : { "Retry-After": value })).toEqual({ kind: "too-many" });
  });
});

describe("signOutEverywhereAndReload", () => {
  const page = () => {
    const note = memory();
    const reload = vi.fn();
    const p: AuthPage = { reload: () => { reload(); }, note };
    return { ...p, reload, data: note.data };
  };

  it("stops the connection first, ends the sessions, forgets the session and reloads, with no note", async () => {
    const p = page();
    const order: string[] = [];
    await signOutEverywhereAndReload(p, () => { order.push("end"); return Promise.resolve("ended"); }, () => { order.push("stop"); });
    expect(order).toEqual(["stop", "end"]);
    expect(p.reload).toHaveBeenCalledOnce();
    expect(p.data.size).toBe(0);
    expect(takeNotReachedNote(p)).toBeNull();
  });

  it("signs this tab out all the same when the server was not reached, and leaves a note for the sign-in screen", async () => {
    const p = page();
    await signOutEverywhereAndReload(p, () => Promise.resolve("unreachable"), () => undefined);
    expect(p.reload).toHaveBeenCalledOnce();
    expect(p.data.get(NOT_REACHED_NOTE_KEY)).toBe("everywhere");
    expect(takeNotReachedNote(p)).toBe("everywhere");
    expect(takeNotReachedNote(p)).toBeNull();
  });

  it("reads no note from a value it never wrote", () => {
    const p = page();
    p.note?.setItem(NOT_REACHED_NOTE_KEY, "1");
    expect(takeNotReachedNote(p)).toBeNull();
    expect(p.data.size).toBe(0);
  });

  it("reloads even when the request itself throws", async () => {
    const p = page();
    await expect(signOutEverywhereAndReload(p, () => Promise.reject(new Error("boom")), () => undefined)).rejects.toThrow("boom");
    expect(p.reload).toHaveBeenCalledOnce();
  });

  it("survives a storage that refuses", async () => {
    const refusing = { getItem: () => { throw new Error("denied"); }, setItem: () => { throw new Error("denied"); }, removeItem: () => { throw new Error("denied"); } };
    const reload = vi.fn();
    await signOutEverywhereAndReload({ reload, note: refusing }, () => Promise.resolve("unreachable"), () => undefined);
    expect(reload).toHaveBeenCalledOnce();
    expect(takeNotReachedNote({ note: refusing })).toBeNull();
  });
});
