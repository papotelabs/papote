// The new-tab page's recent sites (review L6 and L8): a store that cannot be read is read again
// after a wait, and the page never claims there are no sites meanwhile; and a change of the sites
// keeps the page's nodes, adding or removing only the sites that came or went.

import { describe, expect, it, vi } from "vitest";
import { RECENT_KEY } from "../views/recentStore.ts";
import { backend, lifecycle, person, send, settled, shell, start, type World } from "./harness.ts";

lifecycle();

const blank = (n = 1) => person(n, { url: "about:blank", title: "" });
/** The sites' chips in the order the tree shows them (`all` lists nodes in the order they were made). */
const sites = () => [...shell.walk()].filter((n) => n.tag === "ui-chip").map((c) => c.props.label);
const chipIds = () => Object.fromEntries(shell.all("ui-chip").map((c) => [String(c.props.label), c.id]));

/** The tab list is read again now (the tab is shown again). */
async function relist(): Promise<void> {
  shell.shown(false);
  shell.shown(true);
  await settled();
}

describe("recent sites that cannot be read", () => {
  it("are not said to be none, and are read again after a wait", async () => {
    vi.useFakeTimers();
    const state = new Map<string, unknown>([[RECENT_KEY, { seen: ["https://github.com/"], removed: [] }]]);
    await start(backend({ tabs: [blank()], active: "t1" }), {}, state, (s) => { s.stateReadFails = true; });
    const empty = shell.one("ui-empty");
    expect(sites()).toEqual([]);
    expect(empty.props.text).not.toBe("Type an address in the bar above. The sites you open appear here.");
    expect(empty.props.text).toBe("Type an address in the bar above. The recent sites could not be read just now: they are read again shortly.");
    shell.stateReadFails = false;
    await vi.advanceTimersByTimeAsync(2500);
    await settled();
    expect(sites()).toEqual(["github.com"]);
    expect(shell.one("ui-empty").props.text).toBe("Type an address in the bar above, or choose a recent site.");
  });

  it("wait longer after each failure, and stop when the tab goes", async () => {
    vi.useFakeTimers();
    await start(backend({ tabs: [blank()], active: "t1" }), {}, new Map(), (s) => { s.stateReadFails = true; });
    // The recent sites' reads only (the view also reads the person's last open once, at start).
    const reads = () => shell.sent("state-get").filter((m) => (m.keys as unknown[] | undefined)?.includes(RECENT_KEY) === true).length;
    expect(reads()).toBe(1);
    await vi.advanceTimersByTimeAsync(2500);
    expect(reads()).toBe(2);
    await vi.advanceTimersByTimeAsync(2500);
    expect(reads()).toBe(2);
    await vi.advanceTimersByTimeAsync(2000);
    expect(reads()).toBe(3);
    shell.dispose();
    await settled();
    await vi.advanceTimersByTimeAsync(60_000);
    expect(reads()).toBe(3);
  });
});

describe("the new-tab page as its sites change", () => {
  it("keeps its nodes and the sites that stay", async () => {
    const w: World = { tabs: [blank(), person(2), person(3)], active: "t1" };
    await start(backend(w));
    expect(sites()).toEqual(["localhost:5173", "localhost:5172"]);
    const page = shell.one("ui-empty").id;
    const before = chipIds();
    w.tabs.push(person(4, { url: "https://docs.rs/" }));
    await relist();
    expect(sites()).toEqual(["docs.rs", "localhost:5173", "localhost:5172"]);
    expect(shell.one("ui-empty").id).toBe(page);
    expect(chipIds()["localhost:5172"]).toBe(before["localhost:5172"]);
    expect(chipIds()["localhost:5173"]).toBe(before["localhost:5173"]);
  });

  it("keeps the other sites' nodes when one is removed, and says so when the last goes", async () => {
    await start(backend({ tabs: [blank(), person(2), person(3)], active: "t1" }));
    const page = shell.one("ui-empty").id;
    const before = chipIds();
    await send(shell.one("ui-icon-button", { label: "Remove localhost:5173" }), "press");
    expect(sites()).toEqual(["localhost:5172"]);
    expect(chipIds()["localhost:5172"]).toBe(before["localhost:5172"]);
    expect(shell.one("ui-empty").id).toBe(page);
    await send(shell.one("ui-icon-button", { label: "Remove localhost:5172" }), "press");
    expect(sites()).toEqual([]);
    expect(shell.all("ui-heading")).toEqual([]);
    expect(shell.one("ui-empty")).toMatchObject({ id: page, props: { text: "Type an address in the bar above. The sites you open appear here." } });
  });
});
