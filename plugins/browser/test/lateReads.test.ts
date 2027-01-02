// What waits on a read of the tab list (CodeRabbit on PR #430): an agent's link kept for the next
// good read gives way to the person's newer choice; a clicked link's new tab is found though a read
// was dropped for an action still pending; and the share dialog shares only after a fresh read.

import { afterEach, describe, expect, it, vi } from "vitest";
import { agentPage, backend, calls, dialog, lifecycle, note, page, person, press, send, settled, shareWorld, shell, start, strip, type World } from "./harness.ts";

lifecycle();

const leftHeld: (() => void)[] = [];
afterEach(() => { for (const release of leftHeld.splice(0)) release(); });

/** A backend whose `page.tabs` fails while `fail.on`. */
function failing(w: World) {
  const fail = { on: true };
  const handlers = backend(w);
  const read = handlers["page.tabs"] as () => unknown;
  return { fail, handlers: { ...handlers, "page.tabs": () => { if (fail.on) throw new Error("no core"); return read(); } } };
}

describe("an agent's link kept for the next good read", () => {
  const world = (): World => ({ tabs: [person(1), person(2), agentPage("c_abc123def")], active: "t1" });

  /** The tab is up, then a read fails just as an agent's link arrives: the link waits for the next good read. */
  async function askedWhileFailing() {
    const { fail, handlers } = failing(world());
    fail.on = false;
    await start(handlers);
    fail.on = true;
    shell.context({ agent: "c_abc123def" });
    await settled();
    expect(note()).toContain("The tabs could not be read");
    expect(page().props.page).toEqual({ tab: 1 });
    return fail;
  }

  it("is dropped when the person chooses a tab meanwhile", async () => {
    const fail = await askedWhileFailing();
    await send(strip(), "select", { key: "t2" });
    fail.on = false;
    shell.shown(false);
    shell.shown(true);
    await settled();
    expect(page().props.page).toEqual({ tab: 2 });
  });

  it("is dropped when a newer link asks for an address", async () => {
    const fail = await askedWhileFailing();
    shell.context({ open: "https://docs.rs/" });
    await settled();
    fail.on = false;
    shell.shown(false);
    shell.shown(true);
    await settled();
    expect(page().props.page).toEqual({ tab: 1 });
  });
});

describe("a clicked link while a switch of tab is pending", () => {
  it("opens in its new tab once the switch ends, not in a blank tab", async () => {
    const url = "https://example.com/";
    const w: World = { tabs: [person(1), person(2)], active: "t1" };
    const handlers = backend(w);
    const activate = handlers["page.tab_activate"] as (args: Record<string, unknown>) => unknown;
    let release = () => {};
    leftHeld.push(() => { release(); });
    let held = 0;
    // The person's switch is held; the window's own switch to the new tab, after it, is not.
    await start({ ...handlers, "page.tab_activate": (args) => ((held += 1) > 1 ? activate(args) : new Promise((resolve) => { release = () => { resolve(activate(args)); }; })) });
    shell.event(strip(), "select", { key: "t2" });
    await vi.waitFor(() => { expect(calls("page.tab_activate")).toHaveLength(1); });
    shell.context({ open: url }, { clickedLink: url });
    await vi.waitFor(() => { expect(calls("page.tab_new")).toHaveLength(1); });
    // The list read after the new tab is dropped: the switch may have been served after it.
    await vi.waitFor(() => { expect(calls("page.tabs").length).toBeGreaterThan(1); });
    release();
    await vi.waitFor(() => { expect(calls("page.open")).toEqual([{ url, tab: "t100" }]); });
  });
});

describe("the share dialog's read of the tab before it shares", () => {
  it("shares nothing when the list could not be read, says so, and shares on the next press", async () => {
    const w = shareWorld();
    const handlers = backend(w);
    const read = handlers["page.tabs"] as () => unknown;
    let fail = false;
    await start({ ...handlers, "page.tabs": () => { if (fail) throw new Error("no core"); return read(); } });
    await press("Share with an agent…");
    fail = true;
    await send(dialog(), "submit");
    expect(calls("page.share")).toEqual([]);
    expect(dialog().props).toMatchObject({ open: true, busy: false, error: "The tab could not be checked just now. Press Share again." });
    fail = false;
    await send(dialog(), "submit");
    expect(calls("page.share")).toEqual([{ tab: "t1", conversation: "c_fixlayout", level: "read", duration: "untilStopped" }]);
  });
});
