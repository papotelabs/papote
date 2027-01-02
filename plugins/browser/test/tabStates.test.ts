// Each tab's own state while another is shown (views/tabStates.ts): what it keeps, and when the
// load the person asked for has ended.

import { describe, expect, it } from "vitest";
import { initial, started } from "../views/model.ts";
import { listedAtRest, loadEnded, restored, tabStates } from "../views/tabStates.ts";
import { modelTab } from "./harness.ts";

describe("a tab shown again", () => {
  it("shows its address, else what it kept: a call in flight, a load, a refusal, what was typed", () => {
    expect(restored(undefined, modelTab({ url: "https://a.test/" }))).toEqual({ ...initial(), address: "https://a.test/" });
    expect(restored(undefined, modelTab({ url: "about:blank" })).address).toBe("");
    const loading = { ...started(initial(), "b.test"), live: true, error: "old notice" };
    expect(restored(loading, modelTab({ url: "about:blank", loading: true }))).toMatchObject({ address: "b.test", opening: "b.test", busy: true, live: false, error: null });
    // A call's failure that came while the tab was hidden comes back with it; an old notice does not.
    expect(restored({ ...initial(), unread: "the core is gone", error: "the core is gone" }, modelTab()).error).toBe("the core is gone");
    expect(restored({ ...initial(), error: "stream notice" }, modelTab()).error).toBeNull();
    const kept = { ...initial(), address: "https://a.test/old", refused: { url: "http://127.0.0.1:9/", code: "net::ERR_UNSAFE_PORT", over: null } };
    expect(restored(kept, modelTab({ url: "https://a.test/now" }))).toMatchObject({ address: "https://a.test/old", refused: kept.refused });
    // Nothing held: the tab's address now.
    expect(restored({ ...initial(), address: "https://a.test/old" }, modelTab({ url: "https://a.test/now" })).address).toBe("https://a.test/now");
  });
});

describe("the end of a load", () => {
  const opening = { ...started(initial(), "slow.test"), busy: false };

  it("waits while the tab loads or a call runs, and keeps the address over a failed load", () => {
    expect(loadEnded(opening, modelTab({ loading: true }))).toBe(opening);
    expect(loadEnded({ ...opening, busy: true }, modelTab())).toMatchObject({ opening: "slow.test" });
    expect(loadEnded(opening, modelTab({ loadError: "net::ERR_TIMED_OUT" }))).toBe(opening);
    expect(loadEnded(opening, undefined)).toBe(opening);
  });

  it("holds the address while the list still shows the page the open began at, until the tab is seen loading or moves on", () => {
    const from = "https://old.test/";
    const opened = { ...started(initial(), "slow.test", from), busy: false };
    expect(opened.opened).toEqual({ from, loading: false, quiet: 0 });
    // A list answered from the core's last saved state: the old page, loaded.
    expect(loadEnded(opened, modelTab({ url: from }))).toBe(opened);
    // Seen loading, then loaded at the same address: the load ended.
    const seen = loadEnded(opened, modelTab({ url: from, loading: true }));
    expect(seen.opened).toEqual({ from, loading: true, quiet: 0 });
    expect(seen.opening).toBe("slow.test");
    expect(loadEnded(seen, modelTab({ url: from }))).toMatchObject({ opening: null, address: from });
    // Moved on without a list showing the load: the load ended.
    expect(loadEnded(opened, modelTab({ url: "https://slow.test/" }))).toMatchObject({ opening: null, address: "https://slow.test/" });
    // Another call than an open knows no start.
    expect(started(initial(), null, from).opened).toBeNull();
  });

  // QA f_01MB9R4CX1P4H8NFDD179PS5GJ: http://example.com typed on https://example.com/ lands where it began.
  it("ends a load that landed on the page it began at, once the open answered and lists at rest followed", () => {
    const from = "https://example.com/";
    const opened = { ...started(initial(), "http://example.com", from), busy: false };
    const tab = modelTab({ url: from });
    const once = listedAtRest(opened, tab);
    expect(loadEnded(once, tab)).toMatchObject({ opening: "http://example.com" });
    const twice = listedAtRest(once, tab);
    expect(loadEnded(twice, tab)).toMatchObject({ opening: null, address: from });
    // Not counted while the open's call runs, nor while the tab loads or has moved on.
    expect(listedAtRest({ ...opened, busy: true }, tab)).toEqual({ ...opened, busy: true });
    expect(listedAtRest(opened, modelTab({ url: from, loading: true }))).toBe(opened);
    expect(listedAtRest(opened, modelTab({ url: "https://elsewhere.test/" }))).toBe(opened);
    expect(listedAtRest(initial(), tab)).toEqual(initial());
  });

  it("gives the bar back to the page once it loaded, unless the person types", () => {
    expect(loadEnded(opening, modelTab({ url: "https://slow.test/" }))).toMatchObject({ opening: null, address: "https://slow.test/" });
    expect(loadEnded({ ...opening, editing: true, address: "typing" }, modelTab({ url: "https://slow.test/" }))).toMatchObject({ opening: null, address: "typing" });
  });
});

describe("the states kept", () => {
  it("count each tab's calls apart, and forget a closed tab's", () => {
    const st = tabStates();
    expect(st.nextRun("t1")).toBe(1);
    expect(st.nextRun("t2")).toBe(1);
    expect(st.nextRun("t1")).toBe(2);
    st.keep("t1", initial());
    st.nextRun("");
    st.only(new Set(["t2"]));
    expect(st.peek("t1")).toBeUndefined();
    expect(st.lastRun("t1")).toBe(0);
    expect(st.lastRun("t2")).toBe(1);
    expect(st.lastRun("")).toBe(1);
    st.keep("t2", initial());
    expect(st.take("t2")).toEqual(initial());
    expect(st.take("t2")).toBeUndefined();
  });
});
