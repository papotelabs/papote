// A tab that loads when the view starts, or that loaded nothing yet (the core's `loadingUrl`): the
// bar shows where it goes, with Stop, never over what the person types nor over an address the view
// itself opens; a load a page starts keeps the page's address until it commits (no spoofing); the
// load's end gives the bar back to the page, and the site mark never vouches for an address the
// page on screen is not.

import { describe, expect, it } from "vitest";
import { initial, started, stopped, typed } from "../views/model.ts";
import { readTab } from "../views/tabsModel.ts";
import { followLoad, loadEnded, mayFollow, restored, startLoads, unloaded } from "../views/tabStates.ts";
import { at, backend, button, field, hasButton, lifecycle, modelTab, page, person, press, send, settled, shell, start, tabNodes, type WireTab, type World } from "./harness.ts";

lifecycle();

const world = (tabs: WireTab[]): World => ({ tabs, active: "t1" });
const tabOf = (w: World, id = "t1"): WireTab => w.tabs.find((t) => t.id === id) ?? (() => { throw new Error(`no tab ${id}`); })();
const badges = () => shell.all("ui-badge").map((b) => shell.text(b));
/** The tabs are read again, as the poll does every second. */
async function poll(): Promise<void> {
  shell.shown(false);
  shell.shown(true);
  await settled();
}

describe("readTab's loadingUrl", () => {
  const wire = { id: "t1", page: { tab: 1 }, loading: true };

  it("is the address under way, and null from an older core or when it is no address", () => {
    expect(readTab({ ...wire, loadingUrl: "https://docs.rs/" })?.loadingUrl).toBe("https://docs.rs/");
    expect(readTab(wire)?.loadingUrl).toBeNull();
    expect(readTab({ ...wire, loadingUrl: "" })?.loadingUrl).toBeNull();
    expect(readTab({ ...wire, loadingUrl: 3 })?.loadingUrl).toBeNull();
  });
});

describe("startLoads and mayFollow", () => {
  const old = modelTab({ url: "https://old.test/", loading: true, loadingUrl: "https://new.test/" });

  it("let the bar follow only the load under way in the first list, while it neither ends nor commits", () => {
    const first = startLoads(null, [old, modelTab({ id: "t2", page: { tab: 2 } })]);
    expect([...first.keys()]).toEqual(["t1"]);
    expect(mayFollow(first, old)).toBe(true);
    expect(mayFollow(startLoads(first, [{ ...old, loadingUrl: "https://new.test/final" }]), old)).toBe(true);
    const rested = startLoads(first, [{ ...old, loading: false }]);
    expect(mayFollow(startLoads(rested, [old]), old)).toBe(false);
    const committed = { ...old, url: "https://new.test/", loadingUrl: "https://bank.example/" };
    expect(mayFollow(startLoads(first, [committed]), committed)).toBe(false);
    // A tab loading only after the first list: the page's own load, or an agent's.
    expect(mayFollow(startLoads(startLoads(null, []), [old]), old)).toBe(false);
  });

  it("let a tab that loaded nothing yet be followed at any time, never an agent's page", () => {
    expect(mayFollow(null, modelTab({ url: "about:blank", loading: true }))).toBe(true);
    expect(mayFollow(null, old)).toBe(false);
    expect(mayFollow(null, undefined)).toBe(false);
    expect(mayFollow(null, modelTab({ url: "about:blank", agent: "c_x", page: { conversation: "c_x" } }))).toBe(false);
  });
});

describe("followLoad", () => {
  const loading = modelTab({ url: "https://old.test/", loading: true, loadingUrl: "https://new.test/" });

  it("shows the tab's load under way in the bar when the tab is shown, and follows its redirects", () => {
    const s = restored(undefined, loading, true);
    expect(s).toMatchObject({ address: "https://new.test/", opening: "https://new.test/" });
    expect(followLoad(s, loading, true)).toBe(s);
    // The engine no longer says where the load goes: the bar keeps the last address it said.
    expect(followLoad(s, { ...loading, loadingUrl: null }, true)).toBe(s);
    expect(followLoad(s, { ...loading, loadingUrl: "https://new.test/final" }, true)).toMatchObject({ address: "https://new.test/final", opening: "https://new.test/final" });
  });

  it("leaves the bar to the page on screen for a load it may not follow, and gives it back once it may not", () => {
    const fresh = { ...initial(), address: "https://old.test/" };
    expect(followLoad(fresh, loading, false)).toBe(fresh);
    expect(restored(undefined, loading)).toMatchObject({ address: "https://old.test/", opening: null });
    const followed = restored(undefined, loading, true);
    const committed = { ...loading, url: "https://new.test/", loadingUrl: "https://bank.example/" };
    expect(followLoad(followed, committed, false)).toMatchObject({ address: "https://new.test/", opening: null, taken: null });
  });

  it("leaves the bar alone for an older core, a tab at rest, an agent's page, or while the person types", () => {
    const fresh = { ...initial(), address: "https://old.test/" };
    expect(followLoad(fresh, { ...loading, loadingUrl: null }, true)).toBe(fresh);
    expect(followLoad(fresh, { ...loading, loading: false }, true)).toBe(fresh);
    expect(followLoad(fresh, { ...loading, agent: "c_x", page: { conversation: "c_x" } }, true)).toBe(fresh);
    const typing = typed(fresh, "draft");
    expect(followLoad(typing, loading, true)).toBe(typing);
    const typingOver = typed(followLoad(fresh, loading, true), "draft");
    expect(followLoad(typingOver, { ...loading, loadingUrl: "https://new.test/final" }, true).address).toBe("draft");
  });

  it("never replaces an address the view opens, nor runs over its call", () => {
    const own = { ...started(initial(), "slow.test", "https://old.test/"), busy: false };
    expect(followLoad(own, loading, true)).toBe(own);
    const busy = started(initial());
    expect(followLoad(busy, loading, true)).toBe(busy);
  });

  it("does not take up again a load the person stopped, and ends with the load", () => {
    const followed = restored(undefined, loading, true);
    const stop = stopped(followed, loading.url, loading.loadingUrl);
    expect(stop).toMatchObject({ address: "https://old.test/", opening: null });
    expect(followLoad(stop, loading, true)).toEqual(stop);
    const own = stopped(started(initial(), "slow.test", "https://old.test/"), loading.url, loading.loadingUrl);
    expect(followLoad(own, loading, true).address).toBe("https://old.test/");
    // The load ended at a page: loadEnded gives the bar back to it.
    expect(loadEnded(followed, { ...loading, url: "https://new.test/", loading: false, loadingUrl: null })).toMatchObject({ opening: null, address: "https://new.test/" });
    // It ended with no page (still about:blank): the new-tab page again, not a load held forever.
    const blank = modelTab({ url: "about:blank", loading: true, loadingUrl: "https://new.test/" });
    const onBlank = restored(undefined, blank, true);
    expect(followLoad(loadEnded(onBlank, { ...blank, loading: false }), { ...blank, loading: false, loadingUrl: null }, true)).toMatchObject({ opening: null, address: "" });
  });
});

describe("unloaded", () => {
  const onScreen = modelTab({ url: "https://old.test/", loading: true });

  it("is an address being loaded that the page on screen is not, never what the person types nor a Reload", () => {
    expect(unloaded(started(initial(), "https://bank.example/", onScreen.url), onScreen)).toBe(true);
    expect(unloaded(typed(started(initial(), "https://bank.example/", onScreen.url), "draft"), onScreen)).toBe(false);
    expect(unloaded(started(initial()), onScreen)).toBe(false);
    expect(unloaded(started(initial(), "https://old.test/", onScreen.url), onScreen)).toBe(false);
  });
});

describe("a view started on a loading tab", () => {
  it("shows where the load goes, with Stop and no site mark of the page on screen, then the page once loaded", async () => {
    const w = world([person(1, { url: "https://old.test/", title: "Old", loading: true, loadingUrl: "http://new.test/" })]);
    await start(backend(w));
    expect(field().props.value).toBe("http://new.test/");
    expect(button("Stop").icon).toBe("x");
    expect(badges()).toEqual([]);
    // A redirect moves the bar along.
    tabOf(w).loadingUrl = "https://new.test/final";
    await poll();
    expect(field().props.value).toBe("https://new.test/final");
    expect(badges()).toEqual([]);
    Object.assign(tabOf(w), { loading: false, loadingUrl: undefined, url: "https://new.test/final", title: "New" });
    await poll();
    expect(field().props.value).toBe("https://new.test/final");
    expect(hasButton("Reload")).toBe(true);
    expect(badges()).toEqual(["Secure"]);
  });

  it("on a tab that loaded nothing yet draws the loading page, and Stop keeps the address stopped", async () => {
    const w = world([person(1, { url: "about:blank", title: "", loading: true, loadingUrl: "https://slow.test/" })]);
    await start(backend(w));
    expect(field().props.value).toBe("https://slow.test/");
    expect(page().props.page).toEqual({ tab: 1 });
    // Titled by the site it loads, not "New tab", as its bar shows the address.
    expect(tabNodes().map((t) => t.props.label)).toEqual(["slow.test"]);
    await press("Stop");
    expect(hasButton("Reload")).toBe(true);
    expect(field().props.value).toBe("https://slow.test/");
    await poll();
    expect(field().props.value).toBe("https://slow.test/");
    expect(tabNodes().map((t) => t.props.label)).toEqual(["New tab"]);
  });

  it("after Stop shows the page on screen, though a late list still says the load runs", async () => {
    const w = world([person(1, { url: "https://old.test/", loading: true, loadingUrl: "https://new.test/" })]);
    await start(backend(w, { "page.navigate": () => at("https://old.test/") }));
    await press("Stop");
    expect(field().props.value).toBe("https://old.test/");
    await poll();
    expect(field().props.value).toBe("https://old.test/");
  });

  it("never overwrites what the person types", async () => {
    const w = world([person(1, { url: "https://old.test/", loading: true, loadingUrl: "https://new.test/" })]);
    await start(backend(w));
    await send(field(), "input", { value: "draft" });
    tabOf(w).loadingUrl = "https://new.test/final";
    await poll();
    // The view sets no value while the person types: the field still holds what it showed before.
    expect(field().props.value).toBe("https://new.test/");
  });

  it("from an older core, which never says where a load goes, keeps the tab's own address", async () => {
    const w = world([person(1, { url: "https://old.test/", loading: true })]);
    await start(backend(w));
    expect(field().props.value).toBe("https://old.test/");
    expect(hasButton("Stop")).toBe(true);
  });
});

describe("a load the view did not start, on a tab already shown with a page", () => {
  it("spoof: a page that sends itself to a slow other site keeps its own address and mark until the load commits", async () => {
    const w = world([person(1, { url: "https://evil.test/", title: "Evil" })]);
    await start(backend(w));
    Object.assign(tabOf(w), { loading: true, loadingUrl: "https://bank.example/" });
    await poll();
    expect(field().props.value).toBe("https://evil.test/");
    expect(badges()).toEqual(["Secure"]);
    expect(hasButton("Stop")).toBe(true);
    // A redirect of that load moves nothing either.
    tabOf(w).loadingUrl = "https://bank.example/login";
    await poll();
    expect(field().props.value).toBe("https://evil.test/");
  });

  it("is not followed once the load under way at start ended, nor after it committed", async () => {
    const w = world([person(1, { url: "https://old.test/", loading: true, loadingUrl: "https://new.test/" })]);
    await start(backend(w));
    Object.assign(tabOf(w), { loading: false, loadingUrl: undefined, url: "https://new.test/" });
    await poll();
    Object.assign(tabOf(w), { loading: true, loadingUrl: "https://bank.example/" });
    await poll();
    expect(field().props.value).toBe("https://new.test/");
    expect(badges()).toEqual(["Secure"]);
  });

  it("is not followed once the load under way at start committed, though no list showed it at rest", async () => {
    const w = world([person(1, { url: "https://old.test/", loading: true, loadingUrl: "https://new.test/" })]);
    await start(backend(w));
    Object.assign(tabOf(w), { url: "https://new.test/", loadingUrl: "https://bank.example/" });
    await poll();
    expect(field().props.value).toBe("https://new.test/");
  });

  it("on a tab that loaded nothing yet is followed at any time", async () => {
    const w = world([person(1, { url: "about:blank" })]);
    await start(backend(w));
    Object.assign(tabOf(w), { loading: true, loadingUrl: "https://slow.test/" });
    await poll();
    expect(field().props.value).toBe("https://slow.test/");
  });
});

describe("an address the view opens", () => {
  it("shows no site mark of the page on screen while it loads; the mark of the page then shown returns at its end", async () => {
    const w = world([person(1, { url: "https://old.test/" })]);
    await start(backend(w, { "page.open": () => { Object.assign(tabOf(w), { loading: true, loadingUrl: "http://slow.test/" }); return {}; } }));
    expect(badges()).toEqual(["Secure"]);
    await send(field(), "submit", { value: "http://slow.test/" });
    await poll();
    expect(badges()).toEqual([]);
    Object.assign(tabOf(w), { loading: false, loadingUrl: undefined, url: "http://slow.test/" });
    await poll();
    expect(badges()).toEqual(["Not secure"]);
  });

  it("a plain Reload keeps the mark", async () => {
    const w = world([person(1, { url: "https://old.test/" })]);
    await start(backend(w, { "page.navigate": () => { Object.assign(tabOf(w), { loading: true }); return at("https://old.test/"); } }));
    await press("Reload");
    await poll();
    expect(badges()).toEqual(["Secure"]);
  });

  it("stays in the bar while the tab's load goes elsewhere (a redirect), until the load ends", async () => {
    const w = world([person(1, { url: "https://old.test/" })]);
    await start(backend(w, { "page.open": () => { Object.assign(tabOf(w), { loading: true, loadingUrl: "https://slow.test/docs/" }); return {}; } }));
    await send(field(), "submit", { value: "slow.test/docs" });
    await poll();
    expect(field().props.value).toBe("slow.test/docs");
    Object.assign(tabOf(w), { loading: false, loadingUrl: undefined, url: "https://slow.test/docs/" });
    await poll();
    expect(field().props.value).toBe("https://slow.test/docs/");
  });

  it("after Stop shows the page on screen, though a late list still says the load runs", async () => {
    const w = world([person(1, { url: "https://old.test/" })]);
    await start(backend(w, {
      "page.open": () => { Object.assign(tabOf(w), { loading: true, loadingUrl: "https://slow.test/" }); return {}; },
      "page.navigate": () => at("https://old.test/"),
    }));
    await send(field(), "submit", { value: "slow.test" });
    await poll();
    await press("Stop");
    expect(field().props.value).toBe("https://old.test/");
    await poll();
    expect(field().props.value).toBe("https://old.test/");
    expect(badges()).toEqual(["Secure"]);
  });
});
