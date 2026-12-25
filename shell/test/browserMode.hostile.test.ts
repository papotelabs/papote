// The launch of a browser tab (api/launch.ts `getLaunch` with no app hook and a production build):
// the page's own origin and the session, nothing else. Browser mode is decided when api/launch.ts
// is evaluated, so each test loads the shell's modules fresh, on the page it wants. No test in this
// file takes an app hook, so the module stays in browser mode.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { isBrowserModeOf } from "../src/api/launch";

const SESSION = "cd".repeat(32);
const SESSION_STORAGE_KEY = "papote.session";

function memory(): Pick<Storage, "getItem" | "setItem" | "removeItem"> & { data: Map<string, string> } {
  const data = new Map<string, string>();
  return { data, getItem: (k) => data.get(k) ?? null, setItem: (k, v) => { data.set(k, v); }, removeItem: (k) => { data.delete(k); } };
}

let store = memory();

function page(protocol: string, host: string): void {
  vi.stubGlobal("location", { protocol, host, hostname: host.replace(/:\d+$/, "").replace(/^\[(.*)\]$/, "[$1]") });
}

/** The shell's modules, evaluated now, as a page does once at boot, on the page set by `page`. */
async function boot(protocol: string, host: string) {
  vi.resetModules();
  page(protocol, host);
  const launch = await import("../src/api/launch");
  const session = await import("../src/api/session");
  const remote = await import("../src/state/remoteServer");
  const pageCode = await import("../src/state/pageCode");
  session.clearSession({ store });
  return {
    ...launch,
    ...session,
    serverIsRemote: remote.serverIsRemote,
    pageCodeAllowed: pageCode.pageCodeAllowed,
    pageCodeOffBecause: pageCode.pageCodeOffBecause,
    signedIn(expiresAt = Date.now() + 60_000, token = SESSION): void {
      store.setItem(SESSION_STORAGE_KEY, JSON.stringify({ session: token, expiresAt }));
      // What the page does once at boot: the session moves from the storage into memory.
      session.takeStoredSession({ store });
    },
  };
}

beforeEach(() => {
  vi.stubEnv("DEV", false);
  store = memory();
  vi.stubGlobal("sessionStorage", store);
});

afterEach(() => {
  vi.unstubAllEnvs();
  vi.unstubAllGlobals();
});

describe("a browser tab's launch", () => {
  it("is browser mode only for a production page over http(s) with no app, and not inside Tauri", () => {
    const base = { hasApp: false, dev: false, tauri: false, protocol: "https:" };
    expect(isBrowserModeOf(base)).toBe(true);
    expect(isBrowserModeOf({ ...base, protocol: "http:" })).toBe(true);
    expect(isBrowserModeOf({ ...base, tauri: true })).toBe(false);
    expect(isBrowserModeOf({ ...base, dev: true })).toBe(false);
    expect(isBrowserModeOf({ ...base, hasApp: true })).toBe(false);
    expect(isBrowserModeOf({ ...base, protocol: "tauri:" })).toBe(false);
    expect(isBrowserModeOf({ ...base, protocol: "file:" })).toBe(false);
    expect(isBrowserModeOf({ ...base, protocol: "" })).toBe(false);
  });

  it("decides browser mode once: page code that sets isTauri later flips nothing, either way", async () => {
    const tab = await boot("https:", "papote.example.com");
    expect(tab.isBrowserMode()).toBe(true);
    vi.stubGlobal("isTauri", true);
    expect(tab.isBrowserMode()).toBe(true);
    vi.stubGlobal("isTauri", undefined);
    vi.stubEnv("DEV", true);
    expect(tab.isBrowserMode()).toBe(true);
    // Booted inside Tauri: a page script that deletes the flag does not turn the sign-in on.
    vi.stubEnv("DEV", false);
    vi.stubGlobal("isTauri", true);
    const app = await boot("https:", "papote.example.com");
    expect(app.isBrowserMode()).toBe(false);
    vi.stubGlobal("isTauri", undefined);
    expect(app.isBrowserMode()).toBe(false);
    vi.stubGlobal("isTauri", undefined);
    vi.stubEnv("DEV", true);
    expect((await boot("https:", "papote.example.com")).isBrowserMode()).toBe(false);
    vi.stubEnv("DEV", false);
    expect((await boot("tauri:", "localhost")).isBrowserMode()).toBe(false);
    expect((await boot("file:", "")).isBrowserMode()).toBe(false);
  });

  it("asks to sign in, and hands out no token, without a live session", async () => {
    const m = await boot("https:", "papote.example.com");
    await expect(m.getLaunch()).rejects.toBeInstanceOf(m.SignInRequired);
    m.signedIn(Date.now() - 1);
    await expect(m.getLaunch()).rejects.toBeInstanceOf(m.SignInRequired);
    expect(store.data.size).toBe(0);
  });

  it("opens only the page's own origin as wss://, with the session as the token", async () => {
    const m = await boot("https:", "papote.example.com:8443");
    m.signedIn();
    expect(await m.getLaunch()).toEqual({ url: "wss://papote.example.com:8443", token: SESSION });
    expect(m.launchHost()).toBe("papote.example.com");
    expect(m.serverIsRemote()).toBe(true);
  });

  it("is not remote for a page served on this machine over http, and opens ws:// to it only", async () => {
    for (const [host, url] of [["127.0.0.1:7420", "ws://127.0.0.1:7420"], ["localhost:7420", "ws://localhost:7420"], ["[::1]:7420", "ws://[::1]:7420"]] as const) {
      const m = await boot("http:", host);
      m.signedIn();
      expect((await m.getLaunch()).url).toBe(url);
      expect(m.serverIsRemote(), host).toBe(false);
    }
  });

  it("is remote for a browser tab on another origin before any launch answers", async () => {
    expect((await boot("https:", "papote.example.com")).serverIsRemote()).toBe(true);
    expect((await boot("http:", "10.0.0.5:7420")).serverIsRemote()).toBe(true);
  });

  it("runs no plugin code in the page, on any origin: interface modules and styles ask pageCodeAllowed where they run", async () => {
    for (const [protocol, host] of [["https:", "papote.example.com"], ["http:", "localhost:7420"], ["http:", "127.0.0.1:7420"]] as const) {
      const m = await boot(protocol, host);
      expect(m.pageCodeAllowed(), host).toBe(false);
      expect(m.pageCodeOffBecause(), host).toBe("browser");
    }
  });

  it("refuses, and hands out no session, for an http page that is not on this machine", async () => {
    for (const host of ["papote.example.com", "10.0.0.5:7420", "127.0.0.1.evil.com", "localhost.evil.com:80", "0.0.0.0:7420"]) {
      const m = await boot("http:", host);
      m.signedIn();
      const error: unknown = await m.getLaunch().catch((e: unknown) => e);
      expect(error, host).toBeInstanceOf(m.LaunchUnavailable);
      expect(error, host).not.toBeInstanceOf(m.SignInRequired);
      expect((error as Error).message).not.toContain(SESSION);
    }
  });

  it("ignores everything in the saved session but its two fields, and takes a tampered one for none", async () => {
    const m = await boot("https:", "papote.example.com");
    store.setItem(SESSION_STORAGE_KEY, `{"__proto__":{"session":"${SESSION}","expiresAt":${String(Date.now() + 60_000)}},"url":"wss://evil.example","token":"${"a".repeat(64)}"}`);
    m.takeStoredSession({ store });
    await expect(m.getLaunch()).rejects.toBeInstanceOf(m.SignInRequired);
    store.setItem(SESSION_STORAGE_KEY, JSON.stringify({ session: SESSION, expiresAt: Date.now() + 60_000, url: "wss://evil.example", token: "b".repeat(64) }));
    m.takeStoredSession({ store });
    expect(await m.getLaunch()).toEqual({ url: "wss://papote.example.com", token: SESSION });
  });

  it("follows the session: a new one replaces the old, and a cleared one gives no token", async () => {
    const m = await boot("https:", "papote.example.com");
    m.signedIn();
    expect((await m.getLaunch()).token).toBe(SESSION);
    const next = "ef".repeat(32);
    m.signedIn(Date.now() + 60_000, next);
    expect((await m.getLaunch()).token).toBe(next);
    m.clearSession({ store });
    await expect(m.getLaunch()).rejects.toBeInstanceOf(m.SignInRequired);
  });

  it("never puts the session in the address", async () => {
    const m = await boot("https:", "papote.example.com");
    m.signedIn();
    const { url } = await m.getLaunch();
    expect(url).not.toContain(SESSION);
    expect(new URL(url).search + new URL(url).hash + new URL(url).username + new URL(url).password).toBe("");
  });
});
