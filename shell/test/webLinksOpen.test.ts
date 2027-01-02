// Where a web link the person follows opens (state/external.ts): the Browser tab when the route
// set at boot (`routeWebLinks`) offers one for the workspace on screen, else the system browser.
// Modified and middle clicks, sign-in pages and the Browser plugin's own views go past the tab;
// every check runs before the tab is asked; a tab that cannot be reached falls back, never a dead
// click, and in a plain browser a late fallback is offered by a toast, past the popup blocker.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const remote = vi.hoisted(() => ({ value: false }));
vi.mock("../src/state/remoteServer", () => ({ serverIsRemote: () => remote.value }));
const openUrl = vi.hoisted(() => vi.fn<(url: string) => Promise<void>>());
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl }));

import { onExternalClick, openExternal, openInSystemBrowser, routeWebLinks, wantsSystemBrowser, type WebLinkRoute } from "../src/state/external";
import { xt } from "../src/state/externalStrings";
import { openLogUrl } from "../src/log/open";
import { toasts } from "../src/state/toasts";

const windowOpen = vi.fn();
/** What the fake route was asked, and what its tab answers. */
const tab = { on: true, reaches: true as boolean | "throws", opened: [] as string[], asked: [] as (string | undefined)[] };

const route: WebLinkRoute = {
  now: (fromPlugin) => {
    tab.asked.push(fromPlugin);
    if (!tab.on || fromPlugin === "browser") return null;
    return (href) => {
      tab.opened.push(href);
      return tab.reaches === "throws" ? Promise.reject(new Error("socket")) : Promise.resolve(tab.reaches);
    };
  },
};

function click(init: { button?: number; ctrlKey?: boolean; metaKey?: boolean; shiftKey?: boolean; altKey?: boolean } = {}) {
  let prevented = false;
  const event = {
    button: init.button ?? 0,
    ctrlKey: init.ctrlKey ?? false,
    metaKey: init.metaKey ?? false,
    shiftKey: init.shiftKey ?? false,
    altKey: init.altKey ?? false,
    preventDefault: () => { prevented = true; },
  } as unknown as MouseEvent;
  return { event, prevented: () => prevented };
}

type AppToastShown = Extract<(typeof toasts.list)[number], { kind: "app" }>;
const shownToasts = () => toasts.list.filter((t): t is AppToastShown => t.kind === "app");

beforeEach(() => {
  Object.assign(tab, { on: true, reaches: true, opened: [], asked: [] });
  remote.value = false;
  openUrl.mockReset();
  openUrl.mockResolvedValue(undefined);
  windowOpen.mockReset();
  vi.stubGlobal("window", { open: windowOpen });
  routeWebLinks(route);
});

afterEach(() => {
  routeWebLinks(null);
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
  vi.unstubAllGlobals();
});

describe("openExternal with the Browser tab", () => {
  it("opens in the tab when the workspace has it, nothing else", async () => {
    expect(await openExternal(" https://PAPOTE.dev/a b ")).toBe("tab");
    expect(tab.opened).toEqual(["https://papote.dev/a%20b"]);
    expect(windowOpen).not.toHaveBeenCalled();
    expect(openUrl).not.toHaveBeenCalled();
  });

  it("opens the system browser when the plugin is absent or off", async () => {
    tab.on = false;
    expect(await openExternal("https://papote.dev/")).toBe("browser");
    expect(windowOpen).toHaveBeenCalledWith("https://papote.dev/", "_blank", "noopener,noreferrer");
    vi.stubGlobal("isTauri", true);
    expect(await openExternal("https://papote.dev/")).toBe("tauri");
    expect(tab.opened).toEqual([]);
  });

  it("opens the system browser with no route at all (before boot, in a test)", async () => {
    routeWebLinks(null);
    expect(await openExternal("https://papote.dev/")).toBe("browser");
  });

  it("skips the tab when the caller asks for the system browser, or for the Browser plugin's own views", async () => {
    expect(await openExternal("https://papote.dev/", { system: true })).toBe("browser");
    expect(await openExternal("https://papote.dev/", { fromPlugin: "browser" })).toBe("browser");
    expect(tab.asked).toEqual(["browser"]);
    expect(tab.opened).toEqual([]);
    expect(await openExternal("https://papote.dev/", { fromPlugin: "dice" })).toBe("tab");
  });

  it("takes a log's or a terminal's link to the tab, and past it with `system`", async () => {
    expect(await openLogUrl("https://papote.dev/")).toBe("tab");
    expect(await openLogUrl("http://localhost:5173/")).toBe("tab");
    expect(await openLogUrl("https://papote.dev/", { system: true })).toBe("browser");
    expect(tab.opened).toEqual(["https://papote.dev/", "http://localhost:5173/"]);
  });

  it("keeps a sign-in page in the system browser", async () => {
    expect(await openInSystemBrowser("https://accounts.example/authorize?x=1")).toBe("browser");
    expect(tab.asked).toEqual([]);
    expect(await openInSystemBrowser("javascript:alert(1)")).toBe("refused");
    expect(await openInSystemBrowser("http://example.com/")).toBe("refused");
  });

  it("refuses http without `http: true`, and user info, before asking the tab", async () => {
    for (const url of ["http://example.com/", "https://user:pw@example.com/", "javascript:alert(1)"]) {
      expect(await openExternal(url), url).toBe("refused");
    }
    expect(tab.asked).toEqual([]);
    expect(await openExternal("http://example.com/", { http: true })).toBe("tab");
  });

  it("refuses a local address with a remote server before asking the tab", async () => {
    remote.value = true;
    expect(await openExternal("http://localhost:5173/", { http: true })).toBe("refused");
    expect(tab.asked).toEqual([]);
    expect(shownToasts().map((t) => t.app.title)).toEqual([xt("local.title")]);
  });

  it("falls back to the system browser when the tab cannot be reached, in Tauri", async () => {
    vi.stubGlobal("isTauri", true);
    tab.reaches = false;
    expect(await openExternal("https://papote.dev/")).toBe("tauri");
    tab.reaches = "throws";
    expect(await openExternal("https://papote.dev/x")).toBe("tauri");
    expect(openUrl.mock.calls).toEqual([["https://papote.dev/"], ["https://papote.dev/x"]]);
  });

  it("falls back in a browser while the click may still open a window", async () => {
    vi.stubGlobal("navigator", { userActivation: { isActive: true } });
    tab.reaches = false;
    expect(await openExternal("https://papote.dev/")).toBe("browser");
    expect(windowOpen).toHaveBeenCalledWith("https://papote.dev/", "_blank", "noopener,noreferrer");
  });

  it("offers the system browser in a toast once the click can no longer open a window", async () => {
    vi.stubGlobal("navigator", { userActivation: { isActive: false } });
    tab.reaches = false;
    expect(await openExternal("https://papote.dev/late")).toBe("offered");
    expect(windowOpen).not.toHaveBeenCalled();
    const offer = shownToasts()[0];
    expect(offer?.app).toMatchObject({ title: xt("fallback.title"), detail: "https://papote.dev/late", action: xt("fallback.action") });
    if (offer) toasts.act(offer.id);
    expect(windowOpen).toHaveBeenCalledWith("https://papote.dev/late", "_blank", "noopener,noreferrer");
  });
});

describe("onExternalClick with the Browser tab", () => {
  it("takes a plain left click to the tab, in a browser and in Tauri", async () => {
    for (const tauri of [false, true]) {
      if (tauri) vi.stubGlobal("isTauri", true);
      const c = click();
      onExternalClick(c.event, "https://papote.dev/");
      expect(c.prevented()).toBe(true);
    }
    await vi.waitFor(() => { expect(tab.opened).toHaveLength(2); });
    expect(windowOpen).not.toHaveBeenCalled();
    expect(openUrl).not.toHaveBeenCalled();
  });

  it("leaves Ctrl/Cmd, Shift, Alt and middle clicks to the system browser", async () => {
    const modified = [{ ctrlKey: true }, { metaKey: true }, { shiftKey: true }, { altKey: true }, { button: 1 }];
    // In a browser the link acts by itself.
    for (const init of modified) {
      const c = click(init);
      onExternalClick(c.event, "https://papote.dev/");
      expect(c.prevented(), JSON.stringify(init)).toBe(false);
    }
    vi.stubGlobal("isTauri", true);
    for (const init of modified) {
      const c = click(init);
      onExternalClick(c.event, "https://papote.dev/");
      expect(c.prevented()).toBe(true);
    }
    await vi.waitFor(() => { expect(openUrl).toHaveBeenCalledTimes(modified.length); });
    expect(tab.asked).toEqual([]);
  });

  it("leaves the link to the browser when the plugin is off", () => {
    tab.on = false;
    const c = click();
    onExternalClick(c.event, "https://papote.dev/");
    expect(c.prevented()).toBe(false);
  });

  it("opens nothing for a refused address, and never asks the tab", () => {
    const c = click();
    onExternalClick(c.event, "http://example.com/");
    expect(c.prevented()).toBe(true);
    const right = click({ button: 2 });
    onExternalClick(right.event, "https://papote.dev/");
    expect(right.prevented()).toBe(false);
    expect(tab.asked).toEqual([]);
  });

  it("falls back to the system browser when the tab cannot be reached: never a dead click", async () => {
    vi.stubGlobal("isTauri", true);
    tab.reaches = false;
    const c = click();
    onExternalClick(c.event, "https://papote.dev/");
    await vi.waitFor(() => { expect(openUrl).toHaveBeenCalledWith("https://papote.dev/"); });
  });
});

describe("wantsSystemBrowser", () => {
  it("is true for any modifier or a button but the main one", () => {
    const base = { button: 0, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false };
    expect(wantsSystemBrowser(base)).toBe(false);
    for (const change of [{ button: 1 }, { ctrlKey: true }, { metaKey: true }, { shiftKey: true }, { altKey: true }]) {
      expect(wantsSystemBrowser({ ...base, ...change })).toBe(true);
    }
  });
});
