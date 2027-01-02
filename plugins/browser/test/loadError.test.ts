// A page that did not load (views/loadError.ts): the engine's code read from a failure's words,
// the words each code gets, and what the window draws and drives from it.

import { describe, expect, it } from "vitest";
import { drivable, errorPageOf, loadProblem, loadWords, netCode, openFailed, refusalStale } from "../views/loadError.ts";
import { initial, moved, started } from "../views/model.ts";
import { words } from "../views/strings.ts";
import type { Tab } from "../views/tabsModel.ts";

const tab = (over: Partial<Tab> = {}): Tab => ({ id: "t1", page: { tab: 1 }, agent: null, url: "http://127.0.0.1:59999/", title: "", loading: false, closed: false, shares: [], loadError: null, loadingUrl: null, ...over });
const REFUSED = "net::ERR_CONNECTION_REFUSED";

describe("the engine's code", () => {
  it("is read at the end of a failure's words, and nowhere else", () => {
    expect(netCode("could not open http://127.0.0.1:9/: net::ERR_UNSAFE_PORT")).toBe("net::ERR_UNSAFE_PORT");
    expect(netCode(`${REFUSED}\n`)).toBe(REFUSED);
    expect(netCode("could not open x: the origin rules blocked net::ERR_FAILED: not listed")).toBeNull();
    expect(netCode("page.open: only http, https and about:blank addresses open")).toBeNull();
  });

  it.each([
    [REFUSED, "errRefused"], ["net::ERR_NAME_NOT_RESOLVED", "errNoSite"], ["net::ERR_TIMED_OUT", "errTimeout"], ["net::ERR_CONNECTION_TIMED_OUT", "errTimeout"],
    ["net::ERR_INTERNET_DISCONNECTED", "errOffline"], ["net::ERR_CERT_DATE_INVALID", "errCertificate"], ["net::ERR_UNSAFE_PORT", "errPort"], ["net::ERR_BLOCKED_BY_CLIENT", "errBlocked"],
    ["net::ERR_FAILED", "errOther"], ["odd", "errOther"], ["constructor", "errOther"],
  ] as const)("says %s in plain words (%s), naming the host", (code, key) => {
    expect(loadWords(code)).toBe(key);
    const said = words("en").t(key, { host: "127.0.0.1:59999" });
    expect(said).not.toContain("ERR_");
    expect(said).not.toContain("{");
  });
});

describe("what the window draws", () => {
  it("is the tab's own error page, with a Retry that reloads, at the address asked when the engine's page has its own", () => {
    expect(loadProblem(tab(), initial())).toBeNull();
    expect(loadProblem(undefined, initial())).toBeNull();
    expect(loadProblem(tab({ loadError: REFUSED }), initial())).toEqual({ url: "http://127.0.0.1:59999/", code: REFUSED, retry: "reload" });
    const asked = { ...initial(), address: "127.0.0.1:59999" };
    expect(loadProblem(tab({ url: "chrome-error://chromewebdata/", loadError: REFUSED }), asked)?.url).toBe("127.0.0.1:59999");
  });

  it("is an address refused before the page moved, with a Retry that opens it again, until the tab is asked something else", () => {
    const s = openFailed(started(initial(), "http://127.0.0.1:9/"), "http://127.0.0.1:9/", "could not open http://127.0.0.1:9/: net::ERR_UNSAFE_PORT");
    expect(s).toMatchObject({ busy: false, error: null, refused: { url: "http://127.0.0.1:9/", code: "net::ERR_UNSAFE_PORT" } });
    expect(loadProblem(tab({ url: "about:blank" }), s)).toEqual({ url: "http://127.0.0.1:9/", code: "net::ERR_UNSAFE_PORT", retry: "open" });
    expect(started(s).refused).toBeNull();
    expect(moved(s, { url: "http://a.test/", title: "", canGoBack: false, canGoForward: false }).refused).toBeNull();
  });

  it("shows a refusal newer than the error page it stands over, until a page commits", () => {
    const old = tab({ url: "chrome-error://chromewebdata/", loadError: REFUSED });
    expect(errorPageOf(tab())).toBeNull();
    const s = openFailed(started(initial(), "http://127.0.0.1:9/"), "http://127.0.0.1:9/", "could not open http://127.0.0.1:9/: net::ERR_UNSAFE_PORT", errorPageOf(old));
    expect(refusalStale(old, s)).toBe(false);
    expect(loadProblem(old, s)).toEqual({ url: "http://127.0.0.1:9/", code: "net::ERR_UNSAFE_PORT", retry: "open" });
    // The engine committed another error page: it is newer, and named by the address asked for.
    const newer = tab({ url: "chrome-error://chromewebdata/", loadError: "net::ERR_NAME_NOT_RESOLVED" });
    expect(refusalStale(newer, s)).toBe(true);
    expect(loadProblem(newer, s)).toEqual({ url: "http://127.0.0.1:9/", code: "net::ERR_NAME_NOT_RESOLVED", retry: "reload" });
    // A page loaded in its place: nothing failed any more.
    expect(refusalStale(tab(), s)).toBe(true);
    expect(loadProblem(tab(), s)).toBeNull();
  });

  it("keeps a failure that is not a page's load as a notice", () => {
    const s = openFailed(started(initial(), "javascript:1"), "javascript:1", "page.open: only http, https and about:blank addresses open");
    expect(s).toMatchObject({ busy: false, refused: null, error: "page.open: only http, https and about:blank addresses open" });
  });

  it("leaves the toolbar alive over the engine's error page, which has no stream", () => {
    expect(drivable(tab(), initial())).toBe(false);
    expect(drivable(undefined, initial())).toBe(false);
    expect(drivable(tab(), { ...initial(), live: true })).toBe(true);
    expect(drivable(tab({ loadError: REFUSED }), initial())).toBe(true);
  });
});
