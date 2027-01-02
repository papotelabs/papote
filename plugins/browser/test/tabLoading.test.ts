// The person's open answers within about a second while the tab may still load (the core's
// `PERSON_SETTLE`): its end, or its failure, comes only through the tab list (`loading`,
// `loadError`). Stop shows while the tab loads, the bar holds what was typed, a late failure shows
// on its own tab (also once the person comes back to it), and switching, closing or reloading
// meanwhile shows the right tab at once.

import { describe, expect, it, vi } from "vitest";
import {
  at, backend, button, calls, field, hasButton, lifecycle, opened, page, person, rightClick, send, settled, shell, slowCalls, start, strip, menuItem, tabNodes, type WireTab, type World,
} from "./harness.ts";

lifecycle();

const world = (over: Partial<World> = {}): World => ({ tabs: [person(1), person(2)], active: "t1", ...over });
const tabOf = (w: World, id: string): WireTab => w.tabs.find((t) => t.id === id) ?? (() => { throw new Error(`no tab ${id}`); })();
/** The core's open of the person's tab: it answers while the page goes on loading, still at its old address. */
const loadingOpen = (w: World) => (a: Record<string, unknown>) => {
  tabOf(w, String(a.tab ?? w.active)).loading = true;
  return {};
};
/** The tabs are read again, as the poll does every second. */
async function poll(): Promise<void> {
  shell.shown(false);
  shell.shown(true);
  await settled();
}
const errorTitle = () => shell.all("ui-empty").map((n) => n.props.title);

describe("an open that answers while the page loads", () => {
  it("shows Stop while the tab loads and holds the typed address in the bar, never about:blank, then Reload and the page's address", async () => {
    const w = world({ tabs: [person(1, { url: "about:blank", title: "" })] });
    await start(backend(w, { "page.open": loadingOpen(w), "page.history": () => at(tabOf(w, "t1").url) }));
    await send(field(), "submit", { value: "slow.test/docs" });
    expect(opened()).toEqual(["slow.test/docs"]);
    expect(button("Stop").icon).toBe("x");
    expect(field().props.value).toBe("slow.test/docs");
    // The loading page is drawn, not the new-tab page.
    expect(page().props.page).toEqual({ tab: 1 });
    await poll();
    expect(hasButton("Stop")).toBe(true);
    expect(field().props.value).toBe("slow.test/docs");
    Object.assign(tabOf(w, "t1"), { loading: false, url: "https://slow.test/docs", title: "Docs" });
    await poll();
    expect(button("Reload").icon).toBe("rotate-cw");
    expect(field().props.value).toBe("https://slow.test/docs");
  });

  it("shows a late failure on its own tab only, also when the person comes back to it", async () => {
    const w = world();
    await start(backend(w, { "page.open": loadingOpen(w) }));
    await send(field(), "submit", { value: "https://gone.test/" });
    await send(strip(), "select", { key: "t2" });
    expect(field().props.value).toBe("http://localhost:5172/");
    expect(hasButton("Stop")).toBe(false);
    Object.assign(tabOf(w, "t1"), { loading: false, url: "chrome-error://chromewebdata/", loadError: "net::ERR_NAME_NOT_RESOLVED" });
    await poll();
    expect(errorTitle()).toEqual([]);
    expect(page().props.page).toEqual({ tab: 2 });
    await send(strip(), "select", { key: "t1" });
    expect(errorTitle()).toEqual(["This page did not load"]);
    expect(shell.text(shell.one("ui-empty"))).toContain("net::ERR_NAME_NOT_RESOLVED");
    expect(shell.one("ui-empty").props.text).toContain("gone.test");
    expect(field().props.value).toBe("https://gone.test/");
    expect(hasButton("Stop")).toBe(false);
  });

  it("shows on its own tab a refusal that came while the person was on another", async () => {
    const slow = slowCalls();
    await start(backend(world(), { "page.open": slow.handler }));
    shell.event(field(), "submit", { value: "http://127.0.0.1:9/" });
    await vi.waitFor(() => { expect(slow.pending).toHaveLength(1); });
    shell.event(strip(), "select", { key: "t2" });
    await vi.waitFor(() => { expect(page().props.page).toEqual({ tab: 2 }); });
    slow.pending[0]?.reject(new Error("browser.open: could not open http://127.0.0.1:9/: net::ERR_UNSAFE_PORT"));
    await settled();
    expect(errorTitle()).toEqual([]);
    await send(strip(), "select", { key: "t1" });
    expect(errorTitle()).toEqual(["This page did not load"]);
  });
});

describe("during a slow load", () => {
  it("a switch shows the other tab at once, before the backend answers", async () => {
    const w = world();
    const slow = slowCalls();
    await start(backend(w, { "page.open": loadingOpen(w), "page.tab_activate": slow.handler }));
    await send(field(), "submit", { value: "https://slow.test/" });
    shell.event(strip(), "select", { key: "t2" });
    await vi.waitFor(() => { expect(slow.pending).toHaveLength(1); });
    expect(page().props.page).toEqual({ tab: 2 });
    expect(field().props.value).toBe("http://localhost:5172/");
    expect(hasButton("Stop")).toBe(false);
  });

  it("closing the loading tab shows the next one with its own address and Reload", async () => {
    const w = world();
    await start(backend(w, { "page.open": loadingOpen(w) }));
    await send(field(), "submit", { value: "https://slow.test/" });
    await send(strip(), "close", { key: "t1" });
    expect(tabNodes()).toHaveLength(1);
    expect(page().props.page).toEqual({ tab: 2 });
    expect(field().props.value).toBe("http://localhost:5172/");
    expect(hasButton("Stop")).toBe(false);
  });

  it("a reload of another tab from its menu leaves the shown tab's bar and buttons alone", async () => {
    const slow = slowCalls(at("http://localhost:5172/"));
    await start(backend(world(), { "page.navigate": slow.handler }));
    await send(page(), "live", { live: true });
    await rightClick("t2");
    shell.event(menuItem("Reload"), "select");
    await vi.waitFor(() => { expect(slow.pending).toHaveLength(1); });
    expect(calls("page.navigate")).toEqual([{ action: "reload", tab: "t2" }]);
    expect(hasButton("Stop")).toBe(false);
    expect(field().props.value).toBe("http://localhost:5171/");
    shell.event(strip(), "select", { key: "t2" });
    await vi.waitFor(() => { expect(page().props.page).toEqual({ tab: 2 }); });
    expect(hasButton("Stop")).toBe(true);
    slow.pending[0]?.resolve();
    await settled();
    expect(hasButton("Stop")).toBe(false);
  });
});
