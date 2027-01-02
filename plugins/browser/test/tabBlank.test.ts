// The address bar never reads about:blank: on the new-tab page it is empty with its placeholder.
// The fakes answer as the core does: Stop answers where the page is (a load stopped before its page
// came is still at about:blank), and `page.tabs` answers a tab's last state (about:blank, not
// loading) while another call holds the tab (crates/papote-browser `tab_info`).

import { describe, expect, it, vi } from "vitest";
import { at, backend, button, field, hasButton, lifecycle, page, person, press, send, settled, shell, slowCalls, start, submitSlow, tabNodes, type WireTab, type World } from "./harness.ts";

lifecycle();

const tabOf = (w: World, id: string): WireTab => w.tabs.find((t) => t.id === id) ?? (() => { throw new Error(`no tab ${id}`); })();
const blankTab = (): World => ({ tabs: [person(1, { url: "about:blank", title: "" })], active: "t1" });
/** The core's open of the person's tab: it answers while the page goes on loading, still at about:blank. */
const loadingOpen = (w: World) => () => { tabOf(w, "t1").loading = true; return {}; };
async function poll(): Promise<void> {
  shell.shown(false);
  shell.shown(true);
  await settled();
}

describe("Stop on a new tab loading an address", () => {
  it("keeps the address asked for in the bar, editable, once the open answered and the tab still loads", async () => {
    const w = blankTab();
    await start(backend(w, { "page.open": loadingOpen(w) }));
    await send(field(), "submit", { value: "http://10.255.255.1" });
    await poll();
    expect(hasButton("Stop")).toBe(true);
    await press("Stop");
    await poll();
    expect(hasButton("Reload")).toBe(true);
    expect(field().props.value).toBe("http://10.255.255.1");
    expect(field().props.disabled).toBe(false);
  });

  it("keeps it too while the open itself still runs", async () => {
    const slow = slowCalls();
    await start(backend(blankTab(), { "page.open": slow.handler }));
    await submitSlow("http://10.255.255.1");
    // The open is held: `press` would wait for it.
    shell.event(shell.one("ui-icon-button", { label: "Stop" }), "press");
    await vi.waitFor(() => { expect(hasButton("Reload")).toBe(true); });
    expect(field().props.value).toBe("http://10.255.255.1");
    slow.pending[0]?.resolve(); // the stopped open's late answer changes nothing
    await poll();
    expect(field().props.value).toBe("http://10.255.255.1");
  });
});

describe("a link's address opened in the first tab made for it", () => {
  it("shows the page's address once it loaded, though the list read right after the open was the tab's last state", async () => {
    const w: World = { tabs: [], active: null };
    let stale = 0;
    const handlers = backend(w, {
      "page.open": (a) => {
        Object.assign(tabOf(w, String(a.tab)), { url: "https://fast.test/", title: "Fast", loading: false });
        stale = 1;
        return {};
      },
    });
    const list = handlers["page.tabs"] ?? (() => { throw new Error("no page.tabs"); })();
    handlers["page.tabs"] = (a) => {
      if (stale === 0) return list(a);
      stale -= 1;
      return { tabs: w.tabs.map((t) => ({ ...t, url: "about:blank", title: "", loading: false })), active: w.active };
    };
    await start(handlers, { open: "https://fast.test/" });
    await poll();
    expect(tabNodes()).toHaveLength(1);
    await send(field(), "submit", { value: "https://fast.test/" });
    expect(field().props.value).not.toBe("about:blank");
    await poll();
    await send(page(), "live", { live: true });
    expect(field().props.value).toBe("https://fast.test/");
  });
});

describe("Back to the tab's first entry", () => {
  it("shows the new-tab page under an empty bar, with Reload off", async () => {
    const w: World = { tabs: [person(1)], active: "t1" };
    await start(backend(w, {
      "page.history": () => at(tabOf(w, "t1").url, { canGoBack: tabOf(w, "t1").url !== "about:blank", canGoForward: tabOf(w, "t1").url === "about:blank" }),
      "page.navigate": () => {
        Object.assign(tabOf(w, "t1"), { url: "about:blank", title: "" });
        return at("about:blank", { canGoForward: true });
      },
    }));
    await send(page(), "live", { live: true });
    expect(button("Back").disabled).toBe(false);
    await press("Back");
    await poll();
    expect(shell.all("ui-browser")).toEqual([]);
    expect(field().props.value).toBe("");
    expect(field().props.placeholder).not.toBe("");
    expect(button("Reload").disabled).toBe(true);
    expect(button("Forward").disabled).toBe(false);
  });
});
