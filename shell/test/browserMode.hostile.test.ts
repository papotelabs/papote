// The launch of a browser tab (api/launch.ts `getLaunch` with no app hook and a production build):
// the page's own origin and the session, nothing else. No test in this file takes an app hook, so
// the module stays in browser mode.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LaunchUnavailable, SignInRequired, getLaunch, isBrowserMode, launchHost } from "../src/api/launch";
import { SESSION_STORAGE_KEY, clearSession, takeStoredSession } from "../src/api/session";
import { serverIsRemote } from "../src/state/remoteServer";

const SESSION = "cd".repeat(32);

function memory(): Pick<Storage, "getItem" | "setItem" | "removeItem"> & { data: Map<string, string> } {
  const data = new Map<string, string>();
  return { data, getItem: (k) => data.get(k) ?? null, setItem: (k, v) => { data.set(k, v); }, removeItem: (k) => { data.delete(k); } };
}

let store = memory();

function page(protocol: string, host: string): void {
  vi.stubGlobal("location", { protocol, host, hostname: host.replace(/:\d+$/, "").replace(/^\[(.*)\]$/, "[$1]") });
}

function signedIn(expiresAt = Date.now() + 60_000, session = SESSION): void {
  store.setItem(SESSION_STORAGE_KEY, JSON.stringify({ session, expiresAt }));
  // What the page does once at boot: the session moves from the storage into memory.
  takeStoredSession({ store });
}

beforeEach(() => {
  vi.stubEnv("DEV", false);
  store = memory();
  vi.stubGlobal("sessionStorage", store);
  clearSession({ store });
});

afterEach(() => {
  vi.unstubAllEnvs();
  vi.unstubAllGlobals();
});

describe("a browser tab's launch", () => {
  it("is browser mode only for a production page over http(s) with no app, and not inside Tauri", () => {
    page("https:", "papote.example.com");
    expect(isBrowserMode()).toBe(true);
    vi.stubGlobal("isTauri", true);
    expect(isBrowserMode()).toBe(false);
    vi.stubGlobal("isTauri", undefined);
    vi.stubEnv("DEV", true);
    expect(isBrowserMode()).toBe(false);
    vi.stubEnv("DEV", false);
    page("tauri:", "localhost");
    expect(isBrowserMode()).toBe(false);
    page("file:", "");
    expect(isBrowserMode()).toBe(false);
  });

  it("asks to sign in, and hands out no token, without a live session", async () => {
    page("https:", "papote.example.com");
    await expect(getLaunch()).rejects.toBeInstanceOf(SignInRequired);
    signedIn(Date.now() - 1);
    await expect(getLaunch()).rejects.toBeInstanceOf(SignInRequired);
    expect(store.data.size).toBe(0);
  });

  it("opens only the page's own origin as wss://, with the session as the token", async () => {
    page("https:", "papote.example.com:8443");
    signedIn();
    expect(await getLaunch()).toEqual({ url: "wss://papote.example.com:8443", token: SESSION });
    expect(launchHost()).toBe("papote.example.com");
    expect(serverIsRemote()).toBe(true);
  });

  it("is not remote for a page served on this machine over http, and opens ws:// to it only", async () => {
    for (const [host, url] of [["127.0.0.1:7420", "ws://127.0.0.1:7420"], ["localhost:7420", "ws://localhost:7420"], ["[::1]:7420", "ws://[::1]:7420"]] as const) {
      page("http:", host);
      signedIn();
      expect((await getLaunch()).url).toBe(url);
      expect(serverIsRemote(), host).toBe(false);
    }
  });

  it("refuses, and hands out no session, for an http page that is not on this machine", async () => {
    for (const host of ["papote.example.com", "10.0.0.5:7420", "127.0.0.1.evil.com", "localhost.evil.com:80", "0.0.0.0:7420"]) {
      page("http:", host);
      signedIn();
      const error: unknown = await getLaunch().catch((e: unknown) => e);
      expect(error, host).toBeInstanceOf(LaunchUnavailable);
      expect(error, host).not.toBeInstanceOf(SignInRequired);
      expect((error as Error).message).not.toContain(SESSION);
    }
  });

  it("ignores everything in the saved session but its two fields, and takes a tampered one for none", async () => {
    page("https:", "papote.example.com");
    store.setItem(SESSION_STORAGE_KEY, `{"__proto__":{"session":"${SESSION}","expiresAt":${String(Date.now() + 60_000)}},"url":"wss://evil.example","token":"${"a".repeat(64)}"}`);
    takeStoredSession({ store });
    await expect(getLaunch()).rejects.toBeInstanceOf(SignInRequired);
    store.setItem(SESSION_STORAGE_KEY, JSON.stringify({ session: SESSION, expiresAt: Date.now() + 60_000, url: "wss://evil.example", token: "b".repeat(64) }));
    takeStoredSession({ store });
    expect(await getLaunch()).toEqual({ url: "wss://papote.example.com", token: SESSION });
  });

  it("follows the session: a new one replaces the old, and a cleared one gives no token", async () => {
    page("https:", "papote.example.com");
    signedIn();
    expect((await getLaunch()).token).toBe(SESSION);
    const next = "ef".repeat(32);
    signedIn(Date.now() + 60_000, next);
    expect((await getLaunch()).token).toBe(next);
    clearSession({ store });
    await expect(getLaunch()).rejects.toBeInstanceOf(SignInRequired);
  });

  it("never puts the session in the address", async () => {
    page("https:", "papote.example.com");
    signedIn();
    const { url } = await getLaunch();
    expect(url).not.toContain(SESSION);
    expect(new URL(url).search + new URL(url).hash + new URL(url).username + new URL(url).password).toBe("");
  });
});
