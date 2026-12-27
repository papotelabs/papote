// What the shell accepts as its backend's address (api/launch.ts): `{ url, token }` from the app or
// the dev server, an older app's `{ port, token }`, and the browser's own origin, with hostile
// values refused (another scheme, `ws:` to a public host, odd ports, malformed tokens).

import { afterEach, describe, expect, it, vi } from "vitest";
import { LaunchUnavailable, browserLaunch, getLaunch, isBrowserModeOf, isClearTextHost, isLoopbackHost, launchHost, parseLaunch, takeLaunchSeam } from "../src/api/launch";

const TOKEN = ["01234567", "89abcdef"].join("").repeat(2);

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("parseLaunch", () => {
  it("takes ws:// to this machine and wss:// to any host, as host and port only", () => {
    expect(parseLaunch({ url: "ws://127.0.0.1:7420", token: TOKEN })).toEqual({ url: "ws://127.0.0.1:7420", token: TOKEN });
    expect(parseLaunch({ url: "ws://localhost:1", token: TOKEN }).url).toBe("ws://localhost:1");
    expect(parseLaunch({ url: "ws://[::1]:9", token: TOKEN }).url).toBe("ws://[::1]:9");
    expect(parseLaunch({ url: "wss://papote.example.com", token: TOKEN }).url).toBe("wss://papote.example.com");
    expect(parseLaunch({ url: "wss://papote.example.com:8443/", token: TOKEN }).url).toBe("wss://papote.example.com:8443");
    expect(parseLaunch({ url: "WSS://Papote.Example.COM:443", token: TOKEN }).url).toBe("wss://papote.example.com");
  });

  it("keeps an older app's { port, token } as ws://127.0.0.1:<port>, and drops extra fields", () => {
    expect(parseLaunch({ port: 4100, token: TOKEN, extra: "x", __proto__: { evil: 1 } })).toEqual({ url: "ws://127.0.0.1:4100", token: TOKEN });
    expect(parseLaunch({ url: "wss://a.example", port: 1, token: TOKEN, more: true })).toEqual({ url: "wss://a.example", token: TOKEN });
  });

  it("refuses ws:// to a host that is not this machine", () => {
    for (const url of ["ws://example.com:7420", "ws://10.0.0.5:7420", "ws://192.168.1.2", "ws://localhost.evil.com:1", "ws://127.0.0.1.evil.com:1", "ws://[2001:db8::1]:1"]) {
      expect(() => parseLaunch({ url, token: TOKEN }), url).toThrow(LaunchUnavailable);
    }
    expect(() => parseLaunch({ url: "ws://example.com", token: TOKEN })).toThrow(/in clear/);
  });

  it("refuses other schemes, user info, paths, queries, fragments and no host", () => {
    for (const url of [
      "javascript:alert(1)", "data:text/plain,x", "http://127.0.0.1:1", "https://example.com", "file:///etc/passwd", "ftp://example.com",
      "wss://user:pw@example.com", "wss://user@example.com", "wss://example.com/path", "wss://example.com/?q=1", "wss://example.com/#x",
      "wss://", "wss:///x", "//example.com", "example.com", "", " ", "wss://exa mple.com", "wss://example.com:99999", "wss://example.com:-1", "wss://example.com:abc",
    ]) {
      expect(() => parseLaunch({ url, token: TOKEN }), url).toThrow(LaunchUnavailable);
    }
    expect(() => parseLaunch({ url: `wss://example.com/${"a".repeat(3000)}`, token: TOKEN })).toThrow(LaunchUnavailable);
    for (const url of [null, 4100, {}, [], true]) expect(() => parseLaunch({ url, token: TOKEN })).toThrow(LaunchUnavailable);
  });

  it("refuses odd ports in the legacy form", () => {
    for (const port of [0, -1, 1.5, 65536, Number.NaN, Number.POSITIVE_INFINITY, "4100", null, undefined]) {
      expect(() => parseLaunch({ port, token: TOKEN }), String(port)).toThrow(LaunchUnavailable);
    }
  });

  it("refuses tokens that are not 32 to 128 lowercase hex characters, and names none in the refusal", () => {
    for (const token of ["", "a".repeat(31), "a".repeat(129), TOKEN.toUpperCase(), `${TOKEN}\n`, `token.${TOKEN}`, 12345, null, undefined, [TOKEN]]) {
      expect(() => parseLaunch({ url: "wss://a.example", token }), JSON.stringify(token)).toThrow(LaunchUnavailable);
    }
    const bad = "Q".repeat(40);
    expect(() => parseLaunch({ url: "wss://a.example", token: bad })).toThrow(expect.objectContaining({ message: expect.not.stringContaining(bad) as string }));
  });

  it("refuses what is not an object", () => {
    for (const value of [undefined, null, "wss://a.example", 4100, true]) expect(() => parseLaunch(value)).toThrow(LaunchUnavailable);
  });
});

describe("isLoopbackHost", () => {
  it("knows this machine's names and nothing that only looks like them", () => {
    expect(isClearTextHost("a.localhost")).toBe(false);
    expect(parseLaunch({ url: "ws://localhost:1", token: TOKEN }).url).toBe("ws://localhost:1");
    expect(() => parseLaunch({ url: "ws://x.localhost", token: TOKEN })).toThrow(LaunchUnavailable);
    expect(() => browserLaunch(TOKEN, { protocol: "http:", host: "x.localhost", hostname: "x.localhost" })).toThrow(LaunchUnavailable);
    for (const h of ["localhost", "LOCALHOST.", "a.localhost", "127.0.0.1", "127.9.9.9", "::1", "[::1]"]) expect(isLoopbackHost(h), h).toBe(true);
    for (const h of ["", "example.com", "localhost.example.com", "127.0.0.1.example.com", "10.0.0.1", "0.0.0.0", "[::2]", "notlocalhost"]) expect(isLoopbackHost(h), h).toBe(false);
  });
});

describe("browser mode", () => {
  const facts = { hasApp: false, dev: false, tauri: false, protocol: "https:" };

  it("is a production page over http(s) with no app around it", () => {
    expect(isBrowserModeOf(facts)).toBe(true);
    expect(isBrowserModeOf({ ...facts, protocol: "http:" })).toBe(true);
    expect(isBrowserModeOf({ ...facts, hasApp: true })).toBe(false);
    expect(isBrowserModeOf({ ...facts, dev: true })).toBe(false);
    expect(isBrowserModeOf({ ...facts, tauri: true })).toBe(false);
    for (const protocol of ["tauri:", "file:", "papote-frame:", ""]) expect(isBrowserModeOf({ ...facts, protocol }), protocol).toBe(false);
  });

  it("opens the page's own origin as wss://, and ws:// only for http on this machine", () => {
    expect(browserLaunch(TOKEN, { protocol: "https:", host: "papote.example.com", hostname: "papote.example.com" })).toEqual({ url: "wss://papote.example.com", token: TOKEN });
    expect(browserLaunch(TOKEN, { protocol: "https:", host: "papote.example.com:8443", hostname: "papote.example.com" }).url).toBe("wss://papote.example.com:8443");
    expect(browserLaunch(TOKEN, { protocol: "http:", host: "127.0.0.1:7420", hostname: "127.0.0.1" }).url).toBe("ws://127.0.0.1:7420");
    expect(browserLaunch(TOKEN, { protocol: "http:", host: "localhost:7420", hostname: "localhost" }).url).toBe("ws://localhost:7420");
  });

  it("refuses an http page on another host, and any other scheme", () => {
    expect(() => browserLaunch(TOKEN, { protocol: "http:", host: "papote.example.com", hostname: "papote.example.com" })).toThrow(LaunchUnavailable);
    expect(() => browserLaunch(TOKEN, { protocol: "file:", host: "", hostname: "" })).toThrow(LaunchUnavailable);
    expect(() => browserLaunch("short", { protocol: "https:", host: "a.example", hostname: "a.example" })).toThrow(LaunchUnavailable);
  });
});

describe("getLaunch remembers the server's host", () => {
  it("answers the host of the app's launch url, for serverPlace", async () => {
    vi.stubGlobal("window", { __PAPOTE_LAUNCH__: () => Promise.resolve({ url: "wss://papote.example.com:8443", token: TOKEN }) });
    takeLaunchSeam();
    await getLaunch();
    expect(launchHost()).toBe("papote.example.com");
  });

  it("refuses an app that hands a public ws:// address", async () => {
    vi.stubGlobal("window", { __PAPOTE_LAUNCH__: () => Promise.resolve({ url: "ws://papote.example.com:7420", token: TOKEN }) });
    takeLaunchSeam();
    await expect(getLaunch()).rejects.toBeInstanceOf(LaunchUnavailable);
  });
});
