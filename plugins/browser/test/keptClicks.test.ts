// A clicked web link (clicks.ts) and what the Browser tab keeps (keptTabs.ts): the clicked address
// goes to the session by the `keptUrl` rule and never to a bar; a restart's `?open=` with no click
// opens nothing twice; a click that arrives while the kept tabs are put back waits for them, and
// the session is never written without them meanwhile.

import { describe, expect, it, vi } from "vitest";
import { backend, calls, launch, lifecycle, opened, person, settled, shell, start, turns, type World } from "./harness.ts";
import type { Handler } from "./fakeShell.ts";

lifecycle();

const url = "https://example.com/p";

/** A backend whose new tab opens the address asked for, and whose open moves the tab there. */
function moving(w: World, hold = false): { handlers: Record<string, Handler>; release: () => void } {
  let next = 50;
  let waiting: (() => void) | null = null;
  const make = (a: Record<string, unknown>) => {
    const t = person(next, { url: typeof a.url === "string" ? a.url : "about:blank", title: "" });
    next += 1;
    w.tabs.push(t);
    w.active = t.id;
    return t;
  };
  const handlers = backend(w, {
    "page.tab_new": (a) => (hold && waiting === null && next === 50 ? new Promise((resolve) => { waiting = () => resolve(make(a)); }) : make(a)),
    "page.open": (a) => { const t = w.tabs.find((x) => x.id === a.tab); if (t) t.url = String(a.url); return {}; },
  });
  return { handlers, release: () => { waiting?.(); } };
}

describe("a clicked link and the kept state", () => {
  it("is kept in the session without its query or fragment, and never in a bar", async () => {
    const w: World = { tabs: [person(1)], active: "t1" };
    const clickedUrl = `${url}?q=1#part`;
    await start(moving(w).handlers, { open: clickedUrl }, { clickedLink: clickedUrl });
    await vi.waitFor(() => { expect(opened()).toEqual([clickedUrl]); });
    await vi.waitFor(() => { expect((shell.state.get("browser.session") as { urls: string[] } | undefined)?.urls.includes(url)).toBe(true); });
    await settled();
    expect(shell.state.has("browser.bar")).toBe(false);
    // openRecord.ts's `browser.open` (the person's last open, for a few seconds across a reload) is not this file's.
    expect(JSON.stringify([...shell.state].filter(([key]) => key !== "browser.open")).includes("q=1")).toBe(false);
  });

  it("is not replayed by a restart whose address still reads ?open= with no click: the page comes back once", async () => {
    const w: World = { tabs: [], active: null };
    await start(moving(w).handlers, { open: url }, new Map([["browser.session", { urls: [url], front: 0 }]]));
    await settled();
    expect(calls("page.tab_new")).toEqual([{ url }]);
    expect(opened()).toEqual([]);
    expect(w.tabs).toHaveLength(1);
    expect(shell.state.has("browser.bar")).toBe(false);
  });

  it("arriving while the kept tabs are put back, waits for them, and the session keeps them all", async () => {
    const before = { urls: ["https://a.test/"], front: 0 };
    const w: World = { tabs: [], active: null };
    const { handlers, release } = moving(w, true);
    await launch(handlers, {}, { state: new Map([["browser.session", before]]) });
    await vi.waitFor(() => { expect(calls("page.tab_new")).toHaveLength(1); });
    shell.context({ open: url }, { clickedLink: url });
    await turns();
    // The restore still runs: the click has made no tab, and the session is as it was.
    expect(calls("page.tab_new")).toHaveLength(1);
    expect(opened()).toEqual([]);
    expect(shell.state.get("browser.session")).toEqual(before);
    release();
    await vi.waitFor(() => { expect(opened()).toEqual([url]); });
    await vi.waitFor(() => { expect(shell.state.get("browser.session")).toEqual({ urls: ["https://a.test/", url], front: 1 }); });
    expect(calls("page.tab_new")).toEqual([{ url: "https://a.test/" }, {}]);
  });
});
