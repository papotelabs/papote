// The new-tab page's recent sites across reloads of Papote's page (views/recentStore.ts, tab.ts):
// the list and the removals are kept in the view's store, a site removed and opened again (typed or
// by a link clicked in Papote) is listed again, an agent's page is never kept, and a store that cannot be read is never written over.

import { describe, expect, it, vi } from "vitest";
import { MAX_REMOVED, MAX_SEEN, RECENT_KEY, keptUrl, readRecent, recentValue, typedHost } from "../views/recentStore.ts";
import { agentPage, backend, field, lifecycle, opened, person, send, settled, shell, start, strip, type World } from "./harness.ts";

lifecycle();

const blank = (n = 1) => person(n, { url: "about:blank", title: "" });
const sites = () => shell.all("ui-chip").map((c) => c.props.label);
const kept = () => shell.state.get(RECENT_KEY) as { seen: string[]; removed: string[] } | undefined;
const remove = (host: string) => send(shell.one("ui-icon-button", { label: `Remove ${host}` }), "press");

/** Papote's page reloads: the tab is started again over the same backend and the same store. */
async function reload(w: World): Promise<void> {
  const state = shell.state;
  shell.dispose();
  await settled();
  await start(backend(w), {}, state);
}

/** The tab list is read again now (the tab is shown again). */
async function relist(): Promise<void> {
  shell.shown(false);
  shell.shown(true);
  await settled();
}

describe("the recent sites across a reload of Papote's page", () => {
  it("keeps a site removed with Remove removed, though a tab is still open on it", async () => {
    const w: World = { tabs: [blank(), person(2), person(3)], active: "t1" };
    await start(backend(w));
    expect(sites()).toEqual(["localhost:5173", "localhost:5172"]);
    await remove("localhost:5173");
    expect(sites()).toEqual(["localhost:5172"]);
    expect(kept()?.removed).toEqual(["localhost:5173"]);

    await reload(w);
    expect(sites()).toEqual(["localhost:5172"]);
  });

  it("keeps the sites of tabs closed since", async () => {
    const w: World = { tabs: [blank(), person(2, { url: "https://docs.rs/serde?token=abc#top" })], active: "t1" };
    await start(backend(w));
    await send(strip(), "close", { key: "t2" });
    expect(sites()).toEqual(["docs.rs"]);
    // Kept without its query or fragment, where a token would sit.
    expect(kept()?.seen).toEqual(["https://docs.rs/serde"]);

    await reload(w);
    expect(sites()).toEqual(["docs.rs"]);
  });

  it("lists again a site removed once the person opens it again, in the bar or by a link in the page", async () => {
    const w: World = { tabs: [blank(), person(2)], active: "t1" };
    await start(backend(w));
    await remove("localhost:5172");
    expect(kept()?.removed).toEqual(["localhost:5172"]);
    await send(field(), "submit", { value: "localhost:5172" });
    expect(kept()?.removed).toEqual([]);

    // After a reload, t2 is on another host, then follows a link to a removed one: listed again.
    const later: World = { tabs: [blank(), person(2, { url: "http://localhost:5174/" })], active: "t1" };
    await reload(later);
    await remove("localhost:5174");
    shell.state.set(RECENT_KEY, { ...kept(), removed: ["localhost:5174", "localhost:5173", "localhost:5172"] });
    await reload(later);
    expect(sites()).toEqual([]);
    const t2 = later.tabs[1];
    if (t2) t2.url = "http://localhost:5173/next";
    await relist();
    expect(kept()?.removed).toEqual(["localhost:5174", "localhost:5172"]);
    expect(sites()).toEqual(["localhost:5173"]);
  });

  it("lists again a site removed once the person opens it by a link clicked in Papote", async () => {
    const w: World = { tabs: [blank(), person(2)], active: "t1" };
    await start(backend(w));
    await remove("localhost:5172");
    expect(kept()?.removed).toEqual(["localhost:5172"]);
    const url = "http://localhost:5172/docs";
    shell.context({ open: url }, { clickedLink: url });
    await vi.waitFor(() => { expect(opened()).toEqual([url]); });
    await settled();
    expect(kept()?.removed).toEqual([]);
    // The tab shown loads the link; after a reload its new-tab page lists the site again.
    await reload(w);
    expect(sites()).toEqual(["localhost:5172"]);
  });

  it("keeps nothing of an agent's page", async () => {
    await start(backend({ tabs: [blank(), agentPage("c_abc123def", { url: "https://secret.example/q" })], active: "t1" }));
    expect(sites()).toEqual([]);
    expect(JSON.stringify(kept() ?? {})).not.toContain("secret.example");
  });

  it("writes nothing over a store it could not read, and merges what it kept once a read works", async () => {
    const w: World = { tabs: [blank(), person(2)], active: "t1" };
    const state = new Map<string, unknown>([[RECENT_KEY, { seen: ["https://github.com/"], removed: ["docs.rs"] }]]);
    const before = JSON.stringify([...state]);
    await start(backend(w), {}, state, (s) => { s.stateReadFails = true; });
    // The view keeps its own list, from the tabs, and writes nothing over the store.
    expect(sites()).toEqual(["localhost:5172"]);
    await remove("localhost:5172");
    expect(sites()).toEqual([]);
    expect(JSON.stringify([...state])).toBe(before);

    // The store reads again: the next change (t2 goes elsewhere) reads what it kept, merges it, and writes.
    shell.stateReadFails = false;
    const t2 = w.tabs[1];
    if (t2) t2.url = "https://example.org/";
    await relist();
    expect(kept()?.seen).toEqual(["https://github.com/", "http://localhost:5172/", "https://example.org/"]);
    expect([...(kept()?.removed ?? [])].sort((a, b) => a.localeCompare(b))).toEqual(["docs.rs", "localhost:5172"]);
    expect(sites()).toEqual(["example.org", "github.com"]);
  });

  it("goes on when a write fails, and writes again at the next change", async () => {
    const w: World = { tabs: [blank(), person(2), person(3)], active: "t1" };
    await start(backend(w));
    shell.stateWriteFails = true;
    await remove("localhost:5173");
    expect(sites()).toEqual(["localhost:5172"]);
    expect(kept()?.removed ?? []).toEqual([]);
    shell.stateWriteFails = false;
    await remove("localhost:5172");
    expect(kept()?.removed).toEqual(["localhost:5173", "localhost:5172"]);
  });
});

describe("what is kept", () => {
  it("keeps an http(s) address without its user, query or fragment, and no other", () => {
    expect(keptUrl("https://me:pw@docs.rs/a?b=c#d")).toBe("https://docs.rs/a");
    expect(keptUrl("http://localhost:5173")).toBe("http://localhost:5173/");
    expect(keptUrl("about:blank")).toBeNull();
    expect(keptUrl("file:///etc/passwd")).toBeNull();
    expect(keptUrl(`https://docs.rs/${"a".repeat(1000)}`)).toBeNull();
  });

  it("is bounded: the newest addresses once each, the latest removals", () => {
    const seen = Array.from({ length: MAX_SEEN + 5 }, (_, i) => `https://s${i}.example/`);
    const value = recentValue({ seen: [...seen, "https://s0.example/"], removed: Array.from({ length: MAX_REMOVED + 3 }, (_, i) => `h${i}`) });
    expect(value.seen).toHaveLength(MAX_SEEN);
    expect(value.seen.at(-1)).toBe("https://s0.example/");
    expect(value.seen.filter((u) => u === "https://s0.example/")).toHaveLength(1);
    expect(value.removed).toHaveLength(MAX_REMOVED);
    expect(value.removed.at(-1)).toBe(`h${MAX_REMOVED + 2}`);
    const long = recentValue({ seen: Array.from({ length: MAX_SEEN }, (_, i) => `https://s${i}.example/${"p".repeat(900)}`), removed: [] });
    expect(JSON.stringify(long).length).toBeLessThanOrEqual(12_000);
  });

  it("reads anything a store gives back leniently", () => {
    expect(readRecent(undefined)).toEqual({ seen: [], removed: [] });
    expect(readRecent("x")).toEqual({ seen: [], removed: [] });
    expect(readRecent({ seen: [1, "https://docs.rs/", "javascript:1"], removed: ["docs.rs", 5, "", "a b"] })).toEqual({ seen: ["https://docs.rs/"], removed: ["docs.rs"] });
  });

  it("names the host an address typed in the bar opens", () => {
    expect(typedHost(" localhost:5173/x ")).toBe("localhost:5173");
    expect(typedHost("http://Docs.rs/a")).toBe("docs.rs");
    expect(typedHost("example.com")).toBe("example.com");
  });
});
