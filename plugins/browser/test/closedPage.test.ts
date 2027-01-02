// A tab whose page is not open in the engine (its idle stop, a crash: the core keeps the tab with
// the address last read of it, pageClosed.ts). Chosen after a reload of Papote's page, it showed
// "The page is not open" for good, Back, Forward and Reload off, the bar marked "Secure": now it
// opens its address again, once, as a browser restores a tab, and Reload opens it too.

import { describe, expect, it } from "vitest";
import { initial } from "../views/model.ts";
import { closedPages, isClosedFailure, openIfClosed } from "../views/pageClosed.ts";
import { backend, button, calls, hasButton, lifecycle, modelTab, page, person, press, send, shell, start, strip, type WireTab, type World } from "./harness.ts";

lifecycle();

const badges = () => shell.all("ui-badge").map((b) => shell.text(b));
const example = (over: Partial<WireTab> = {}) => person(2, { url: "https://example.com/", title: "Example Domain", closed: true, ...over });
const twoTabs = (t2 = example()): World => ({ tabs: [person(1), t2], active: "t1" });
const CLOSED = "the page has closed (the browser stopped or the page crashed); `open` it again";
/** The core answers for a tab as its list says: one `closed` has no page to read. */
const closedHistory = (w: World) => ({
  "page.history": (a: Record<string, unknown>) => {
    const t = w.tabs.find((x) => x.id === a.tab);
    if (t?.closed === true) throw new Error(CLOSED);
    return { url: t?.url ?? "", canGoBack: false, canGoForward: false };
  },
});

describe("a tab whose page is not open", () => {
  it("opens its address once when chosen, and again only after its page was seen open", async () => {
    const w = twoTabs();
    // The core's open makes the tab's page again.
    await start(backend(w, { ...closedHistory(w), "page.open": (a) => { Object.assign(w.tabs.find((t) => t.id === a.tab) ?? {}, { closed: false }); return {}; } }));
    await send(strip(), "select", { key: "t2" });
    expect(badges()).toEqual([]);
    await send(page(), "live", { live: false });
    expect(calls("page.open")).toEqual([{ url: "https://example.com/", tab: "t2" }]);
    await send(page(), "live", { live: false });
    expect(calls("page.open")).toHaveLength(1);
    await send(page(), "live", { live: true });
    expect(badges()).toEqual(["Secure"]);
    Object.assign(w.tabs[1] ?? {}, { closed: true }); // the engine stopped again
    await send(page(), "live", { live: false });
    expect(calls("page.open")).toHaveLength(2);
  });

  it("shows no site mark and keeps Reload on when the open fails, and Reload opens it again", async () => {
    const w = twoTabs();
    await start(backend(w, { ...closedHistory(w), "page.open": () => { throw new Error("the browser could not start"); } }));
    await send(strip(), "select", { key: "t2" });
    expect(badges()).toEqual([]);
    await send(page(), "live", { live: false });
    expect(calls("page.open")).toHaveLength(1);
    expect(badges()).toEqual([]);
    expect(button("Back").disabled).toBe(true);
    expect(button("Reload").disabled).toBe(false);
    await press("Reload");
    expect(calls("page.open")).toEqual([{ url: "https://example.com/", tab: "t2" }, { url: "https://example.com/", tab: "t2" }]);
    expect(calls("page.navigate")).toEqual([]);
  });

  it("never loads again a page that is open, when the word that one closed comes late for the tab shown before", async () => {
    const w = twoTabs(example({ closed: false }));
    await start(backend(w, closedHistory(w)));
    await send(strip(), "select", { key: "t2" });
    await send(page(), "live", { live: false });
    expect(calls("page.history")).toContainEqual({ tab: "t2" });
    expect(calls("page.open")).toEqual([]);
    await send(page(), "live", { live: true });
    expect(badges()).toEqual(["Secure"]);
  });

  it("never opens a new tab's page", async () => {
    await start(backend(twoTabs(person(2, { url: "about:blank", title: "", closed: true }))));
    await send(strip(), "select", { key: "t2" });
    expect(shell.all("ui-browser")).toEqual([]); // the new-tab page stands in its place
    expect(calls("page.open")).toEqual([]);
  });

  it("opens its address on Reload when the core answers that its page closed, the list not saying so", async () => {
    const w: World = { tabs: [person(1, { url: "https://example.com/" })], active: "t1" };
    await start(backend(w, { "page.navigate": () => { throw new Error(CLOSED); } }));
    await send(page(), "live", { live: true });
    await press("Reload");
    expect(calls("page.open")).toEqual([{ url: "https://example.com/", tab: "t1" }]);
    expect(hasButton("Reload")).toBe(true);
  });

  it("opens nothing when another navigation hears that the page closed: only Reload opens the address again", async () => {
    await expect(openIfClosed(new Error(CLOSED), modelTab(), false)).rejects.toThrow("the page has closed");
  });

  it("keeps another failure of Reload its own", async () => {
    const w: World = { tabs: [person(1, { url: "https://example.com/" })], active: "t1" };
    await start(backend(w, { "page.navigate": () => { throw new Error("page crashed"); } }));
    await send(page(), "live", { live: true });
    await press("Reload");
    expect(calls("page.open")).toEqual([]);
    expect(shell.all("ui-callout", { anchor: "note" }).map((n) => shell.text(n)).join(" ")).toContain("page crashed");
  });

  it("retries an error page whose page closed by opening its address", async () => {
    await start(backend(twoTabs(example({ url: "http://10.255.255.7/", loadError: "net::ERR_CONNECTION_TIMED_OUT" }))));
    await send(strip(), "select", { key: "t2" });
    await send(shell.byText("ui-button", "Retry"), "press");
    expect(calls("page.open")).toEqual([{ url: "http://10.255.255.7/", tab: "t2" }]);
  });

  it("tells the core's closed-page answers from any other", () => {
    expect(isClosedFailure(CLOSED)).toBe(true);
    expect(isClosedFailure("no page is open: `open` one first")).toBe(true);
    expect(isClosedFailure("net::ERR_FAILED")).toBe(false);
  });
});

describe("closedPages", () => {
  const shutTab = modelTab({ id: "t2", url: "https://example.com/", closed: true });

  it("opens a tab's page again only over no call, typed text, refusal or error page, once until seen open", () => {
    const pages = closedPages();
    expect(pages.reopen(shutTab, { ...initial(), busy: true })).toBe(false);
    expect(pages.reopen(shutTab, { ...initial(), editing: true })).toBe(false);
    expect(pages.reopen(shutTab, { ...initial(), refused: { url: "https://example.com/", code: "net::ERR_FAILED", over: null } })).toBe(false);
    expect(pages.reopen({ ...shutTab, loadError: "net::ERR_FAILED" }, initial())).toBe(false);
    expect(pages.reopen({ ...shutTab, agent: "c_x" }, initial())).toBe(false);
    expect(pages.reopen(shutTab, initial())).toBe(true);
    expect(pages.reopen(shutTab, initial())).toBe(false);
    pages.live("t2", true);
    expect(pages.reopen(shutTab, initial())).toBe(true);
  });

  it("counts a page not open from its stream until it says open, and forgets closed tabs", () => {
    const pages = closedPages();
    const open = { ...shutTab, closed: false };
    expect(pages.shut(open)).toBe(false);
    pages.live("t2", false);
    expect(pages.shut(open)).toBe(true);
    expect(pages.reopen(open, initial())).toBe(true);
    pages.only(new Set(["t1"]));
    expect(pages.shut(open)).toBe(false);
    expect(pages.reopen({ ...shutTab }, initial())).toBe(true); // the tried mark went with the tab
    expect(pages.shut(undefined)).toBe(false);
    pages.live(undefined, false); // no tab shown: nothing kept
    expect(pages.shut(open)).toBe(false);
  });
});
