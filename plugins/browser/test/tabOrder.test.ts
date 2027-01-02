// The tab list as the person acts on it (review L1 to L4, and Close other tabs): a read started
// before the person's last action is dropped, and showing the tab reads once; a refused activation
// puts the active tab back with the note on it; an open made before the first list keeps its state
// in the first tab shown; an agent's link waits for a good read; and Close your other tabs never
// closes the person's tabs from an agent's page.

import { afterEach, describe, expect, it, vi } from "vitest";
import { agentPage, backend, calls, field, hasButton, launch, lifecycle, list, menuItem, note, page, person, rightClick, settled, shell, start, strip, tabByLabel, tabNodes, type World } from "./harness.ts";

lifecycle();

/** What a test left held is answered before `lifecycle` waits for the shell (hooks after run last first). */
const leftHeld: (() => void)[] = [];
afterEach(() => { for (const release of leftHeld.splice(0)) release(); });

const snapshot = (w: World) => JSON.parse(JSON.stringify(list(w))) as unknown;

/** A `page.tabs` that answers the list as it was when asked, held while `hold.on`. */
function heldTabs(w: World) {
  const hold = { on: false, waiting: [] as (() => void)[] };
  leftHeld.push(() => { release(); });
  const handler = () => {
    const answer = snapshot(w);
    if (!hold.on) return answer;
    return new Promise((resolve) => { hold.waiting.push(() => { resolve(answer); }); });
  };
  const release = () => { hold.on = false; for (const r of hold.waiting.splice(0)) r(); };
  return { hold, handler, release };
}

describe("a read of the tabs older than the person's click", () => {
  it("does not flip the active tab back", async () => {
    const w: World = { tabs: [person(1), person(2)], active: "t1" };
    const tabs = heldTabs(w);
    await start(backend(w, { "page.tabs": tabs.handler }));
    tabs.hold.on = true;
    shell.shown(false);
    shell.shown(true);
    await vi.waitFor(() => { expect(tabs.hold.waiting).toHaveLength(1); });
    tabs.hold.on = false;
    shell.event(strip(), "select", { key: "t2" });
    await vi.waitFor(() => { expect(calls("page.tab_activate")).toEqual([{ tab: "t2" }]); });
    await vi.waitFor(() => { expect(page().props.page).toEqual({ tab: 2 }); });
    tabs.release();
    await settled();
    expect(tabByLabel("Page 2").props.current).toBe(true);
    expect(page().props.page).toEqual({ tab: 2 });
  });

  it("is read once when the tab is shown again", async () => {
    await start(backend({ tabs: [person(1)], active: "t1" }));
    const before = calls("page.tabs").length;
    shell.shown(false);
    shell.shown(true);
    await settled();
    expect(calls("page.tabs")).toHaveLength(before + 1);
  });
});

describe("a refused activation", () => {
  it("puts the active tab back and shows the refusal on it", async () => {
    await start(backend({ tabs: [person(1), person(2)], active: "t1" }, { "page.tab_activate": () => { throw new Error("t2 is busy"); } }));
    shell.event(strip(), "select", { key: "t2" });
    await settled();
    expect(tabByLabel("Page 1").props.current).toBe(true);
    expect(page().props.page).toEqual({ tab: 1 });
    expect(note()).toContain("t2 is busy");
    // The next read keeps it.
    shell.shown(false);
    shell.shown(true);
    await settled();
    expect(note()).toContain("t2 is busy");
  });
});

describe("an open made before the first tab list", () => {
  it("carries its load, its address and its answer into the first tab shown", async () => {
    const w: World = { tabs: [person(1, { url: "about:blank", title: "" })], active: "t1" };
    const tabs = heldTabs(w);
    tabs.hold.on = true;
    let opened: (() => void) | null = null;
    leftHeld.push(() => { (opened as (() => void) | null)?.(); });
    await launch(backend(w, { "page.tabs": tabs.handler, "page.open": () => new Promise((resolve) => { opened = () => { resolve({}); }; }) }));
    await vi.waitFor(() => { expect(tabs.hold.waiting.length).toBeGreaterThan(0); });
    shell.event(field(), "submit", { value: "docs.rs" });
    await vi.waitFor(() => { expect(calls("page.open")).toEqual([{ url: "docs.rs" }]); });
    await vi.waitFor(() => { expect(hasButton("Stop")).toBe(true); });
    tabs.release();
    await vi.waitFor(() => { expect(tabNodes()).toHaveLength(1); });
    expect(hasButton("Stop")).toBe(true);
    expect(field().props.value).toBe("docs.rs");
    const t1 = w.tabs[0];
    if (t1) { t1.url = "https://docs.rs/"; t1.title = "Docs.rs"; }
    (opened as (() => void) | null)?.();
    await vi.waitFor(() => { expect(hasButton("Reload")).toBe(true); });
    await settled();
    expect(field().props.value).toBe("https://docs.rs/");
  });
});

describe("an agent's link while the tabs cannot be read", () => {
  it("waits for a good read rather than say the agent has no page", async () => {
    let fail = true;
    const w: World = { tabs: [person(1), agentPage("c_abc123def")], active: "t1" };
    const handlers = backend(w);
    const read = handlers["page.tabs"] as () => unknown;
    await start({ ...handlers, "page.tabs": () => { if (fail) throw new Error("no core"); return read(); } }, { agent: "c_abc123def" });
    expect(note()).toContain("The tabs could not be read: no core");
    expect(note()).not.toContain("That agent has no open page now.");
    fail = false;
    shell.shown(false);
    shell.shown(true);
    await settled();
    expect(page().props.page).toEqual({ conversation: "c_abc123def" });
    expect(note()).toBe("");
  });

  it("says the agent has no page once a good read lacks it", async () => {
    let fail = true;
    const w: World = { tabs: [person(1)], active: "t1" };
    const handlers = backend(w);
    const read = handlers["page.tabs"] as () => unknown;
    await start({ ...handlers, "page.tabs": () => { if (fail) throw new Error("no core"); return read(); } }, { agent: "c_abc123def" });
    fail = false;
    shell.shown(false);
    shell.shown(true);
    await settled();
    expect(note()).toContain("That agent has no open page now.");
  });
});

describe("a link's address waiting in the bar (review L5)", () => {
  const asked = "http://localhost:8080/admin";

  it("drops its warning once the person types over it, and keeps it on Reload while the link's address stays", async () => {
    await start(backend({ tabs: [person(1)], active: "t1" }), { open: asked });
    expect(field().props.value).toBe(asked);
    expect(note()).toContain("A link asks to open the address in the bar");
    shell.event(shell.one("ui-icon-button", { label: "Reload" }), "press");
    await settled();
    expect(field().props.value).toBe(asked);
    expect(note()).toContain("A link asks to open the address in the bar");
    shell.event(field(), "input", { value: "docs.rs", seq: 1 });
    await settled();
    expect(note()).toBe("");
    expect(calls("page.open")).toEqual([]);
  });
});

describe("the share dialog with no one to share with", () => {
  it("does not say a conversation needs a page to be listed (review L5)", async () => {
    await start(backend({ tabs: [person(1)], active: "t1", conversations: [] }));
    await rightClick("t1");
    shell.event(menuItem("Share with an agent…"), "select");
    await settled();
    expect(shell.text(shell.one("ui-form-dialog"))).toContain("No conversation to share with yet. Start a conversation in this workspace, then share the tab with it.");
    expect(shell.text(shell.one("ui-form-dialog"))).not.toContain("once its agent has a browser page");
  });
});

describe("Close your other tabs", () => {
  it("is off on an agent's page, which can only be closed, and closes nothing there", async () => {
    const agent = agentPage("c_abc123def");
    await start(backend({ tabs: [person(1), person(2), agent], active: "t1" }));
    await rightClick(agent.id);
    expect(menuItem("Close your other tabs").props.disabled).toBe(true);
    shell.event(menuItem("Close your other tabs"), "select");
    await settled();
    expect(calls("page.tab_close")).toEqual([]);
    expect(tabNodes()).toHaveLength(3);
  });

  it("says it closes the person's own tabs, and keeps the agents' pages", async () => {
    await start(backend({ tabs: [person(1), person(2), agentPage("c_abc123def")], active: "t1" }));
    await rightClick("t1");
    expect(menuItem("Close your other tabs").props.disabled).toBe(false);
    shell.event(menuItem("Close your other tabs"), "select");
    await settled();
    expect(calls("page.tab_close")).toEqual([{ tab: "t2" }]);
    expect(tabNodes().map((t) => t.props.key)).toEqual(["t1", "c_abc123def"]);
  });
});
