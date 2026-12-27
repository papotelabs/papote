// @vitest-environment jsdom
// The browser sign-in's flow around the session: the sign-in screen's states (state/signIn.ts),
// "session lost" and Sign out (state/browserAuth.ts), and the connection handing a refused session
// back to the sign-in (api/connection.ts `onAuthLost`).

import { describe, expect, it, vi, type Mock } from "vitest";
import { Connection } from "../src/api/connection";
import { SignInRequired } from "../src/api/launch";
import { SESSION_STORAGE_KEY, loadSession, takeStoredSession, type SignInResult } from "../src/api/session";
import { ENDED_NOTE_KEY, NOT_REACHED_NOTE_KEY, sessionLost, setConnectionStop, signOutAndReload, takeEndedNote, takeNotReachedNote, type AuthPage } from "../src/state/browserAuth";
import { createSignIn, signInError, signInNotice } from "../src/state/signIn";
import { sit } from "../src/state/signInStrings";
import { FakeSocket, settle } from "./fakes";

const TOKEN = "ab".repeat(32);
/** A sign-out the server answered. */
const ended = () => Promise.resolve("ended" as const);

function page(): AuthPage & { data: Map<string, string>; reload: Mock<() => void> } {
  const data = new Map<string, string>();
  return {
    data,
    reload: vi.fn<() => void>(),
    note: { getItem: (k) => data.get(k) ?? null, setItem: (k, v) => { data.set(k, v); }, removeItem: (k) => { data.delete(k); } },
  };
}

describe("the sign-in screen's states", () => {
  const form = (result: SignInResult | Promise<SignInResult>, notice?: string) => {
    const onDone = vi.fn();
    const signIn = vi.fn<(key: string) => Promise<SignInResult>>(() => Promise.resolve(result));
    return { c: createSignIn({ signIn, onDone, ...(notice === undefined ? {} : { notice }) }), onDone, signIn };
  };

  it("signs in, drops the key and calls onDone", async () => {
    const { c, onDone, signIn } = form({ kind: "ok", session: { session: "s", expiresAt: 1 } });
    c.setKey(`  ${TOKEN} `);
    await c.submit();
    expect(signIn).toHaveBeenCalledWith(TOKEN);
    expect(onDone).toHaveBeenCalledOnce();
    expect(c.key()).toBe("");
    expect(c.error()).toBeNull();
    expect(c.busy()).toBe(false);
  });

  it("says what each refusal was, and keeps the key typed", async () => {
    const cases: [SignInResult, string][] = [
      [{ kind: "wrong-key" }, sit("error.wrong")],
      [{ kind: "too-many" }, sit("error.tooMany")],
      [{ kind: "unreachable" }, sit("error.unreachable")],
      [{ kind: "unexpected" }, sit("error.unexpected")],
    ];
    for (const [result, words] of cases) {
      const { c, onDone } = form(result);
      c.setKey(TOKEN);
      await c.submit();
      expect(c.error()).toBe(words);
      expect(c.key()).toBe(TOKEN);
      expect(onDone).not.toHaveBeenCalled();
      expect(signInError(result)).toBe(words);
    }
    expect(sit("error.tooMany")).toMatch(/try again later/i);
    expect(signInError({ kind: "ok", session: { session: "s", expiresAt: 1 } })).toBeNull();
  });

  it("asks for a key before sending anything", async () => {
    const { c, signIn } = form({ kind: "wrong-key" });
    c.setKey("   ");
    await c.submit();
    expect(c.error()).toBe(sit("error.empty"));
    expect(signIn).not.toHaveBeenCalled();
  });

  it("is busy while a request is out and sends one at a time", async () => {
    let release: (r: SignInResult) => void = () => undefined;
    const { c, signIn } = form(new Promise<SignInResult>((resolve) => { release = resolve; }));
    c.setKey(TOKEN);
    const first = c.submit();
    expect(c.busy()).toBe(true);
    await c.submit();
    release({ kind: "wrong-key" });
    await first;
    expect(signIn).toHaveBeenCalledOnce();
    expect(c.busy()).toBe(false);
  });

  it("shows the note first when the session ended", () => {
    expect(form({ kind: "wrong-key" }, sit("expired")).c.error()).toBe(sit("expired"));
  });
});

describe("session lost and sign out", () => {
  it("forgets the session, leaves a note once, and reloads", () => {
    const p = page();
    sessionStorage.setItem(SESSION_STORAGE_KEY, JSON.stringify({ session: TOKEN, expiresAt: Date.now() + 10_000 }));
    sessionLost(p);
    expect(sessionStorage.getItem(SESSION_STORAGE_KEY)).toBeNull();
    expect(p.reload).toHaveBeenCalledOnce();
    expect(p.data.get(ENDED_NOTE_KEY)).toBe("1");
    expect(takeEndedNote(p)).toBe(true);
    expect(takeEndedNote(p)).toBe(false);
  });

  it("reads no note where storage fails", () => {
    const broken: AuthPage["note"] = { getItem: () => { throw new Error("no"); }, setItem: () => { throw new Error("no"); }, removeItem: () => { throw new Error("no"); } };
    expect(takeEndedNote({ note: broken })).toBe(false);
    const reload = vi.fn();
    expect(() => { sessionLost({ note: broken, reload }); }).not.toThrow();
    expect(reload).toHaveBeenCalledOnce();
  });

  it("signs out, then reloads, even when ending the session fails", async () => {
    const p = page();
    const end = vi.fn(ended);
    await signOutAndReload(p, end);
    expect(end).toHaveBeenCalledOnce();
    expect(p.reload).toHaveBeenCalledOnce();
    expect(takeNotReachedNote(p)).toBeNull();
    const q = page();
    await expect(signOutAndReload(q, () => Promise.reject(new Error("offline")))).rejects.toThrow("offline");
    expect(q.reload).toHaveBeenCalledOnce();
  });

  it("says on the sign-in screen that the server was not reached, as Sign out everywhere does, in its own words", async () => {
    const p = page();
    // A note an earlier sign-out left is replaced, not kept.
    p.data.set(NOT_REACHED_NOTE_KEY, "everywhere");
    await signOutAndReload(p, () => Promise.resolve("unreachable"), () => undefined);
    expect(p.reload).toHaveBeenCalledOnce();
    expect(p.data.get(NOT_REACHED_NOTE_KEY)).toBe("session");
    const note = takeNotReachedNote(p);
    expect(note).toBe("session");
    expect(signInNotice(false, note)).toBe(sit("signOut.notReached"));
    expect(takeNotReachedNote(p)).toBeNull();
    // Reached this time: the note of the time before is gone.
    p.data.set(NOT_REACHED_NOTE_KEY, "session");
    await signOutAndReload(p, ended, () => undefined);
    expect(p.data.has(NOT_REACHED_NOTE_KEY)).toBe(false);
  });

  it("words each note the page before left, a session that ended first", () => {
    expect(signInNotice(false, null)).toBeUndefined();
    expect(signInNotice(true, null)).toBe(sit("expired"));
    expect(signInNotice(true, "session")).toBe(sit("expired"));
    expect(signInNotice(false, "everywhere")).toBe(sit("everywhere.notReached"));
    expect(sit("signOut.notReached")).not.toBe(sit("everywhere.notReached"));
    expect(sit("signOut.notReached")).toMatch(/could not be reached/);
  });

  it("stops the connection first, then ends the session, then clears it and reloads", async () => {
    const p = page();
    const order: string[] = [];
    p.reload.mockImplementation(() => { order.push("reload"); });
    sessionStorage.setItem(SESSION_STORAGE_KEY, JSON.stringify({ session: TOKEN, expiresAt: Date.now() + 60_000 }));
    takeStoredSession();
    await signOutAndReload(p, () => { order.push(loadSession() === null ? "end (cleared)" : "end"); return ended(); }, () => { order.push("stop"); });
    // The injected `end` stands for `signOut`, which clears the session itself; the page clears it again either way.
    expect(order).toEqual(["stop", "end", "reload"]);
    expect(loadSession()).toBeNull();
  });

  it("stops the connection that state/client.ts registered, by default", async () => {
    const stop = vi.fn();
    setConnectionStop(stop);
    await signOutAndReload(page(), ended);
    expect(stop).toHaveBeenCalledOnce();
    setConnectionStop(() => undefined);
  });

  it("is never a lost session, and leaves no 'session ended' note, even when the server closes the socket", async () => {
    const p = page();
    p.data.set(ENDED_NOTE_KEY, "1");
    const during = page();
    // The connection's own close (a 401 probe) reaches sessionLost while the DELETE is out.
    await signOutAndReload(p, () => { sessionLost(during); return ended(); }, () => undefined);
    expect(during.reload).not.toHaveBeenCalled();
    expect(during.data.has(ENDED_NOTE_KEY)).toBe(false);
    expect(p.data.has(ENDED_NOTE_KEY)).toBe(false);
    expect(p.reload).toHaveBeenCalledOnce();
    // Once the page reloaded the guard is down: a later lost session counts again.
    sessionLost(during);
    expect(during.reload).toHaveBeenCalledOnce();
  });

  it("reloads even when the stop itself fails or the note cannot be removed", async () => {
    const broken: AuthPage["note"] = { getItem: () => null, setItem: () => undefined, removeItem: () => { throw new Error("no"); } };
    const reload = vi.fn();
    await expect(signOutAndReload({ note: broken, reload }, ended, () => { throw new Error("stuck"); })).rejects.toThrow("stuck");
    expect(reload).toHaveBeenCalledOnce();
  });
});

describe("Connection in a browser tab", () => {
  function setup(getLaunch: () => Promise<{ url: string; token: string }>) {
    const sockets: FakeSocket[] = [];
    const timers: (() => void)[] = [];
    const lost = vi.fn();
    const connection = new Connection({
      getLaunch,
      openSocket: (url, protocols) => { const s = new FakeSocket(url, protocols); sockets.push(s); return s; },
      setTimer: (fn) => { timers.push(fn); return timers.length; },
      clearTimer: () => undefined,
      onAuthLost: lost,
      probeSession: () => Promise.resolve("refused"),
    });
    return { connection, sockets, timers, lost };
  }

  it("opens the launch's wss address with the session as the token", async () => {
    const { connection, sockets } = setup(() => Promise.resolve({ url: "wss://papote.example.com", token: TOKEN }));
    connection.start();
    await settle();
    expect(sockets[0]?.url).toBe("wss://papote.example.com");
    expect(sockets[0]?.protocols).toEqual(["papote.v1", `token.${TOKEN}`]);
    connection.stop();
  });

  it("goes back to sign-in when there is no live session", async () => {
    const { connection, lost, sockets } = setup(() => Promise.reject(new SignInRequired("Sign in to continue.")));
    connection.start();
    await settle();
    expect(lost).toHaveBeenCalledOnce();
    expect(sockets).toEqual([]);
    expect(connection.status().kind).toBe("failed");
  });

  it("takes the session as refused when the server says so after a socket closed before opening, not before", async () => {
    const { connection, sockets, timers, lost } = setup(() => Promise.resolve({ url: "wss://papote.example.com", token: TOKEN }));
    connection.start();
    await settle();
    expect(lost).not.toHaveBeenCalled();
    sockets[0]?.drop();
    await settle();
    expect(lost).toHaveBeenCalledOnce();
    expect(connection.status()).toEqual({ kind: "failed", reason: "The backend refused the session." });
    for (const fn of timers.splice(0)) fn();
    await settle();
    expect(sockets).toHaveLength(1);
  });

  it("does not count a socket that opened", async () => {
    const { connection, sockets, timers, lost } = setup(() => Promise.resolve({ url: "wss://papote.example.com", token: TOKEN }));
    connection.start();
    for (let i = 0; i < 5; i += 1) {
      await settle();
      sockets[i]?.open();
      sockets[i]?.drop();
      for (const fn of timers.splice(0)) fn();
    }
    expect(lost).not.toHaveBeenCalled();
    connection.stop();
  });
});
