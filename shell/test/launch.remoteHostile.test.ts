// Hostile values for the backend's address (api/launch.ts), as an app hook, a compromised app or a
// man in the middle of the hook's answer might hand them: IP spellings of this machine, URL parser
// tricks, a value that changes between reads, and what the shell keeps from one launch to the next.
// launchRemote.test.ts has the plain cases.

import { afterEach, describe, expect, it, vi } from "vitest";
import { LaunchUnavailable, getLaunch, launchHost, parseLaunch, takeLaunchSeam } from "../src/api/launch";
import { openLogUrl } from "../src/log/open";
import { serverIsRemote } from "../src/state/remoteServer";

const TOKEN = ["01234567", "89abcdef"].join("").repeat(2);
const OTHER = ["fedcba98", "76543210"].join("").repeat(2);

afterEach(() => {
  vi.unstubAllGlobals();
});

function withApp(launch: () => Promise<unknown>): void {
  vi.stubGlobal("window", { __PAPOTE_LAUNCH__: launch });
  takeLaunchSeam();
}

describe("ws:// and the spellings of this machine", () => {
  it("takes what the URL parser turns into loopback, and keeps only the parsed host", () => {
    expect(parseLaunch({ url: "ws://2130706433:7420", token: TOKEN }).url).toBe("ws://127.0.0.1:7420");
    expect(parseLaunch({ url: "ws://0x7f.1:7420", token: TOKEN }).url).toBe("ws://127.0.0.1:7420");
    expect(parseLaunch({ url: "ws://127.1:7420", token: TOKEN }).url).toBe("ws://127.0.0.1:7420");
    expect(parseLaunch({ url: "WS://LOCALHOST.:7420", token: TOKEN }).url).toBe("ws://localhost.:7420");
  });

  it("refuses ws:// to anything else, however it is spelled", () => {
    for (const url of [
      "ws://[::ffff:127.0.0.1]:1", "ws://[::ffff:7f00:1]:1", "ws://0.0.0.0:1", "ws://0:1", "ws://[::]:1", "ws://[0:0:0:0:0:0:0:2]:1",
      "ws://localhost.evil.com:1", "ws://localhost%2eevil.com:1", "ws://127.0.0.1%2eevil.com:1", "ws://127.0.0.1.:1.evil.com",
      "ws://127.0.0.1@evil.com", "ws://localhost:pw@evil.com", "ws://evil.com#@127.0.0.1", "ws://evil.com?@127.0.0.1",
      "ws://evil.com\\@127.0.0.1", "ws://evil.com\u0000.localhost", "ws://evil.com\u202e.localhost", "ws://evil\uff0ecom:1", "WS://EVIL.COM",
      "ws://127.0.0.1\u3002evil.com",
    ]) {
      expect(() => parseLaunch({ url, token: TOKEN }), JSON.stringify(url)).toThrow(LaunchUnavailable);
    }
  });

  it("refuses every other way to smuggle a host, a path or a scheme in", () => {
    for (const url of [
      "wss://good.example\\@evil.example", "wss://good.example/\\@evil.example", "wss://good.example:443@evil.example", "wss:/\\good.example", "wss:good.example",
      "wss:////good.example", "\twss://good.example", " wss://good.example", "wss://good.example ", "wss://good.example\n/x", "https://good.example", "WSS\u0000://good.example",
      "wss://good.example:443:80", "wss://[good.example]", "wss://[::1", "wss://good.example/%2e%2e", "wss://good.example:0x50",
    ]) {
      let url2: string | undefined;
      try { url2 = parseLaunch({ url, token: TOKEN }).url; } catch { url2 = undefined; }
      // Whatever is accepted is a bare host[:port] on one origin: nothing of the attacker's string survives.
      if (url2 !== undefined) expect(url2, JSON.stringify(url)).toMatch(/^wss:\/\/good\.example(:\d+)?$/);
    }
    for (const url of ["wss://good.example\\@evil.example", "wss://good.example:443@evil.example", "wss://good.example/\\@evil.example", "wss://[good.example]", "wss://good.example:443:80"]) {
      expect(() => parseLaunch({ url, token: TOKEN }), url).toThrow(LaunchUnavailable);
    }
  });

  it("refuses an address that is not a string, however it prints", () => {
    const printsAsWss = { toString: () => "wss://good.example", valueOf: () => "wss://good.example" };
    for (const url of [printsAsWss, ["wss://good.example"], new String("wss://good.example"), Symbol("x"), 1n]) {
      expect(() => parseLaunch({ url, token: TOKEN })).toThrow(LaunchUnavailable);
    }
  });

  it("does not take a token or an address from a prototype-pollution key", () => {
    const polluted: unknown = JSON.parse(`{"__proto__":{"token":"${TOKEN}","url":"wss://good.example"},"constructor":{"prototype":{"token":"${TOKEN}"}}}`);
    expect(() => parseLaunch(polluted)).toThrow(LaunchUnavailable);
    expect(({} as Record<string, unknown>).token).toBeUndefined();
  });

  // parseLaunch reads each field once: a getter answering differently later checks nothing else.
  it("returns the token it checked, even from an object that answers differently on each read", () => {
    let reads = 0;
    const shifting = { url: "wss://good.example", get token(): string { reads += 1; return reads === 1 || reads === 2 ? TOKEN : "not hex\r\nX-Evil: 1"; } };
    const launch = parseLaunch(shifting);
    expect(launch.token).toMatch(/^[0-9a-f]{32,128}$/);
  });
});

describe("what the shell keeps from one launch to the next", () => {
  it("asks the hook again each time, so a rotated token or a switched backend replaces the old one", async () => {
    let answer: unknown = { url: "wss://papote.example.com", token: TOKEN };
    withApp(() => Promise.resolve(answer));
    expect(await getLaunch()).toEqual({ url: "wss://papote.example.com", token: TOKEN });
    expect(serverIsRemote()).toBe(true);
    answer = { port: 4100, token: OTHER };
    expect(await getLaunch()).toEqual({ url: "ws://127.0.0.1:4100", token: OTHER });
    expect(launchHost()).toBe("127.0.0.1");
    expect(serverIsRemote()).toBe(false);
    answer = { url: "wss://other.example", token: TOKEN };
    expect(await getLaunch()).toEqual({ url: "wss://other.example", token: TOKEN });
    expect(serverIsRemote()).toBe(true);
  });

  it("gives no token at all when the hook turns hostile after a good answer", async () => {
    let answer: unknown = { url: "wss://papote.example.com", token: TOKEN };
    withApp(() => Promise.resolve(answer));
    await getLaunch();
    for (answer of [{ url: "ws://evil.example:1", token: TOKEN }, { url: "wss://papote.example.com", token: `${TOKEN}\n` }, null, "wss://x", { url: "wss://a.example@b.example", token: TOKEN }]) {
      await expect(getLaunch(), JSON.stringify(answer)).rejects.toBeInstanceOf(LaunchUnavailable);
    }
  });

  it("keeps the last good host after a refusal, which only makes the gating stricter, never looser", async () => {
    let answer: unknown = { url: "wss://papote.example.com", token: TOKEN };
    withApp(() => Promise.resolve(answer));
    await getLaunch();
    answer = { url: "ws://evil.example", token: TOKEN };
    await getLaunch().catch(() => undefined);
    expect(launchHost()).toBe("papote.example.com");
    expect(serverIsRemote()).toBe(true);
  });

  it("drops the hook from window once taken, and ignores one that is not a function", async () => {
    withApp(() => Promise.resolve({ port: 4100, token: TOKEN }));
    expect((globalThis as { window?: { __PAPOTE_LAUNCH__?: unknown } }).window?.__PAPOTE_LAUNCH__).toBeUndefined();
    vi.stubGlobal("window", { __PAPOTE_LAUNCH__: { port: 1, token: OTHER } });
    takeLaunchSeam();
    await expect(getLaunch()).resolves.toEqual({ url: "ws://127.0.0.1:4100", token: TOKEN });
  });
});

describe("remote gating by the host the launch named", () => {
  async function on(url: string): Promise<void> {
    withApp(() => Promise.resolve({ url, token: TOKEN }));
    await getLaunch();
  }

  it("calls remote every host that only looks like this machine", async () => {
    for (const url of ["wss://127.0.0.1.evil.com", "wss://localhost.evil.com", "wss://notlocalhost", "wss://0.0.0.0", "wss://[::ffff:127.0.0.1]:8443", "wss://[::2]", "wss://localhostx:1", "wss://10.0.0.1"]) {
      await on(url);
      expect(serverIsRemote(), url).toBe(true);
    }
  });

  it("calls local this machine's own spellings", async () => {
    for (const url of ["wss://localhost", "wss://LOCALHOST.:1", "wss://[::1]:8443", "wss://127.0.0.1", "wss://127.1.2.3", "wss://2130706433", "wss://x.localhost"]) {
      await on(url);
      expect(serverIsRemote(), url).toBe(false);
    }
  });

  it("opens no http link a server process printed when remote, whatever it is", async () => {
    await on("wss://papote.example.com");
    const open = vi.fn();
    vi.stubGlobal("window", { open });
    for (const href of ["http://[::1]:3000/", "http://127.0.0.1:1/", "HTTP://LOCALHOST:5173/", "http://2130706433/", "http://0x7f.1/", "http://localhost./"]) {
      expect(await openLogUrl(href), href).toBe("refused");
    }
    expect(open).not.toHaveBeenCalled();
  });

  it("opens, with this machine's server, only loopback http: no lookalike, no user info, no other scheme", async () => {
    await on("ws://127.0.0.1:7420");
    const open = vi.fn();
    vi.stubGlobal("window", { open });
    for (const href of [
      "http://127.0.0.1.evil.com/", "http://localhost.evil.com/", "http://localhost@evil.com/", "http://evil.com#@localhost/", "http://[::ffff:7f00:1]/", "http://0.0.0.0/",
      "http://[::2]/", "javascript:alert(1)", "file:///etc/passwd", "ws://localhost/", "data:text/html,x",
    ]) {
      expect(await openLogUrl(href), href).toBe("refused");
    }
    expect(open).not.toHaveBeenCalled();
  });
});
