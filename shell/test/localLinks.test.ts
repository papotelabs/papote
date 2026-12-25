// Links that point at this computer or its network (state/localLinks.ts), and what openExternal and
// the click handler do with one when the server is another machine (state/external.ts).

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const remote = vi.hoisted(() => ({ value: true }));
vi.mock("../src/state/remoteServer", () => ({ serverIsRemote: () => remote.value }));
const openUrl = vi.hoisted(() => vi.fn<(url: string) => Promise<void>>());
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl }));

import { onExternalClick, openExternal } from "../src/state/external";
import { xt } from "../src/state/externalStrings";
import { pointsAtThisComputer } from "../src/state/localLinks";
import { toasts } from "../src/state/toasts";

describe("pointsAtThisComputer", () => {
  it.each([
    "http://localhost/", "https://LOCALHOST:8443/x", "http://localhost./", "http://app.localhost/", "http://127.0.0.1:5173/", "http://127.9.9.9/",
    "https://[::1]:7420/", "http://10.0.0.5/", "http://10.255.255.255/", "http://172.16.0.1/", "http://172.31.255.255/", "http://192.168.1.20:8080/",
    "http://169.254.169.254/latest/meta-data", "http://printer/", "https://nas/", "http://nas./",
    // The URL parser turns these spellings into the addresses above.
    "http://2130706433/", "http://0x7f.1/", "http://0xa.0.0.1/", "http://017700000001/",
  ])("is true for %s", (href) => { expect(pointsAtThisComputer(href)).toBe(true); });

  it.each([
    "https://papote.dev/docs", "http://example.com/", "http://8.8.8.8/", "http://172.15.0.1/", "http://172.32.0.1/", "http://192.169.0.1/", "http://169.253.0.1/",
    "http://11.0.0.1/", "http://128.0.0.1/", "https://localhost.example.com/", "http://notlocalhost.net/", "https://[2001:db8::1]/", "http://user.example/a.b",
    // Not an http(s) address: the callers' own checks refuse these.
    "javascript:alert(1)", "file:///etc/passwd", "ftp://localhost/", "not a url", "",
  ])("is false for %s", (href) => { expect(pointsAtThisComputer(href)).toBe(false); });
});

describe("a link a remote server's text gave", () => {
  const windowOpen = vi.fn();
  const told = () => toasts.list.filter((t) => t.kind === "app");

  beforeEach(() => {
    remote.value = true;
    openUrl.mockReset();
    openUrl.mockResolvedValue(undefined);
    windowOpen.mockReset();
    vi.stubGlobal("window", { open: windowOpen });
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    for (const t of [...toasts.list]) toasts.dismiss(t.id);
  });

  it("is refused with a toast when it points at this computer or its network, in a browser and in Tauri", async () => {
    for (const tauri of [false, true]) {
      if (tauri) vi.stubGlobal("isTauri", true);
      for (const url of ["https://localhost/", "https://192.168.1.2/", "https://printer/", "https://[::1]/"]) {
        expect(await openExternal(url), url).toBe("refused");
      }
    }
    expect(openUrl).not.toHaveBeenCalled();
    expect(windowOpen).not.toHaveBeenCalled();
    expect(told().length).toBeGreaterThan(0);
    expect(JSON.stringify(told())).toContain(xt("local.title"));
    expect(JSON.stringify(told())).toContain(xt("local.detail"));
  });

  it("refuses an http link of a note that allows them, the same way", async () => {
    expect(await openExternal("http://127.0.0.1:3000/", { http: true })).toBe("refused");
    expect(windowOpen).not.toHaveBeenCalled();
  });

  it("stops the click on such a link: nothing opens, in a browser or in Tauri", () => {
    for (const tauri of [false, true]) {
      if (tauri) vi.stubGlobal("isTauri", true);
      let prevented = false;
      onExternalClick({ button: 0, preventDefault: () => { prevented = true; } } as unknown as MouseEvent, "https://nas/");
      expect(prevented, String(tauri)).toBe(true);
    }
    expect(openUrl).not.toHaveBeenCalled();
    expect(told().length).toBeGreaterThan(0);
  });

  it("opens a public link as before", async () => {
    expect(await openExternal("https://papote.dev/docs")).toBe("browser");
    expect(windowOpen).toHaveBeenCalledOnce();
    expect(told()).toEqual([]);
    let prevented = false;
    onExternalClick({ button: 0, preventDefault: () => { prevented = true; } } as unknown as MouseEvent, "https://papote.dev/docs");
    expect(prevented).toBe(false);
  });

  it("opens a link to this computer when the server is this computer", async () => {
    remote.value = false;
    expect(await openExternal("http://localhost:5173/", { http: true })).toBe("browser");
    expect(told()).toEqual([]);
  });
});
