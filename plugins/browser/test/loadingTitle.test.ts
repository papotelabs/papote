// A tab still loading, with no title of its own (a new tab, an error page), is titled in the strip
// by the site of the address it loads, when the bar may show that address (tabStates.ts
// `loadingAddress`): after a reload of Papote's page it was "New tab" until the load ended, while
// its bar showed the address. Never the address of a load a page started itself.

import { describe, expect, it, vi } from "vitest";
import { initial } from "../views/model.ts";
import { loadingAddress } from "../views/tabStates.ts";
import { backend, field, lifecycle, modelTab, person, send, start, strip, tabNodes, type World } from "./harness.ts";

lifecycle();

const labels = () => tabNodes().map((t) => t.props.label);
const poll = () => vi.advanceTimersByTimeAsync(1000);

describe("loadingAddress", () => {
  const blank = modelTab({ url: "about:blank", loading: true, loadingUrl: "http://10.255.255.8/" });

  it("is the load the bar may show, on a tab with no title of its own", () => {
    expect(loadingAddress(blank, initial(), true, null)).toBe("http://10.255.255.8/");
    expect(loadingAddress(blank, initial(), false, null)).toBeNull();
    expect(loadingAddress(modelTab({ url: "about:blank" }), { ...initial(), opening: "slow.test" }, false, null)).toBe("slow.test");
    expect(loadingAddress(modelTab({ url: "about:blank" }), initial(), false, "https://slow.test/")).toBe("https://slow.test/");
    const failed = modelTab({ url: "http://10.255.255.7/", title: "10.255.255.7", loadError: "net::ERR_CONNECTION_TIMED_OUT" });
    expect(loadingAddress(failed, { ...initial(), opening: "http://10.255.255.8/" }, false, null)).toBe("http://10.255.255.8/");
  });

  it("is none for a page with its own title, an agent's page, about:blank or nothing loading", () => {
    expect(loadingAddress({ ...blank, title: "Old" }, { ...initial(), opening: "https://a.test/" }, true, null)).toBeNull();
    expect(loadingAddress({ ...blank, agent: "c_x" }, initial(), true, null)).toBeNull();
    expect(loadingAddress(modelTab({ url: "about:blank" }), { ...initial(), opening: "about:blank" }, true, null)).toBeNull();
    expect(loadingAddress({ ...blank, loading: false }, initial(), true, null)).toBeNull();
  });
});

describe("the strip's title of a tab that loads", () => {
  it("is the site a new tab loads when the view starts, the shown tab and a hidden one", async () => {
    const w: World = {
      tabs: [person(1, { url: "about:blank", title: "", loading: true, loadingUrl: "http://10.255.255.8/" }), person(2, { url: "about:blank", title: "", loading: true, loadingUrl: "https://docs.rs/" })],
      active: "t1",
    };
    await start(backend(w));
    expect(field().props.value).toBe("http://10.255.255.8/");
    expect(labels()).toEqual(["10.255.255.8", "docs.rs"]);
  });

  it("is the site the person opens in a new tab, until its page has a title", async () => {
    vi.useFakeTimers();
    const t1 = person(1, { url: "about:blank", title: "" });
    await start(backend({ tabs: [t1], active: "t1" }));
    expect(labels()).toEqual(["New tab"]);
    await send(field(), "submit", { value: "https://slow.test/" });
    expect(labels()).toEqual(["slow.test"]);
    Object.assign(t1, { url: "https://slow.test/", title: "Slow" });
    await poll();
    await poll();
    expect(labels()).toEqual(["Slow"]);
  });

  it("is where a hidden tab's open ended, not the address it asked for", async () => {
    vi.useFakeTimers();
    const t2 = person(2, { url: "about:blank", title: "" });
    await start(backend({ tabs: [person(1), t2], active: "t1" }));
    await send(strip(), "select", { key: "t2" });
    await send(field(), "submit", { value: "http://a.test/" });
    await send(strip(), "select", { key: "t1" });
    expect(labels()).toEqual(["Page 1", "a.test"]);
    Object.assign(t2, { url: "https://b.test/" }); // it redirected, and its page has no title
    await poll();
    expect(labels()).toEqual(["Page 1", "b.test"]);
  });

  it("follows the redirects of a hidden tab's load under way at start", async () => {
    vi.useFakeTimers();
    const t2 = person(2, { url: "about:blank", title: "", loading: true, loadingUrl: "http://a.test/" });
    await start(backend({ tabs: [person(1), t2], active: "t2" }));
    await send(strip(), "select", { key: "t1" });
    expect(labels()).toEqual(["Page 1", "a.test"]);
    Object.assign(t2, { loadingUrl: "https://b.test/" });
    await poll();
    expect(labels()).toEqual(["Page 1", "b.test"]);
  });

  it("spoof: keeps the error page's site when the page starts a load of its own", async () => {
    vi.useFakeTimers();
    const t1 = person(1, { url: "http://10.255.255.7/", title: "", loadError: "net::ERR_CONNECTION_TIMED_OUT" });
    await start(backend({ tabs: [t1], active: "t1" }));
    Object.assign(t1, { loading: true, loadingUrl: "https://bank.example/" });
    await poll();
    expect(labels()).toEqual(["10.255.255.7"]);
  });

  it("spoof: keeps a hidden error page's site when the page starts a load of its own", async () => {
    vi.useFakeTimers();
    const t2 = person(2, { url: "http://10.255.255.7/", title: "", loadError: "net::ERR_CONNECTION_TIMED_OUT" });
    await start(backend({ tabs: [person(1), t2], active: "t2" }));
    await send(strip(), "select", { key: "t1" });
    Object.assign(t2, { loading: true, loadingUrl: "https://bank.example/" });
    await poll();
    expect(labels()).toEqual(["Page 1", "10.255.255.7"]);
  });
});
