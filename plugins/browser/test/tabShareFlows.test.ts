// Sharing a tab as it goes in use: a tab closed while its share dialog is open, a background tab's
// menu, Close your other tabs among several, and shares that end by themselves between two reads.

import { describe, expect, it } from "vitest";
import { agentPage, backend, calls, dialog, lifecycle, menuItem, note, person, press, rightClick, send, settled, share, shareWorld as world, shell, start, strip, tabByLabel, tabNodes, type World } from "./harness.ts";

lifecycle();

/** The backend reads the list again: the shell hides and shows the tab, which reads at once. */
async function reread(): Promise<void> {
  shell.shown(false);
  shell.shown(true);
  await settled();
}

/** A backend whose `page.share` refuses a tab it no longer lists, as the real one does. */
const strict = (w: World) => backend(w, {
  "page.share": (a) => {
    const t = w.tabs.find((x) => x.id === a.tab);
    if (!t) throw new Error(`page.share: no tab ${String(a.tab)}`);
    t.shares = [share(a.level as "read" | "control", { conversation: String(a.conversation) })];
    return { tabs: w.tabs, active: w.active };
  },
});

describe("a tab closed while its share dialog is open", () => {
  it("shows the refusal in the dialog, which stays open, and the strip keeps the tabs left", async () => {
    const w = world();
    await start(strict(w));
    await press("Share with an agent…");
    await send(strip(), "close", { key: "t1" });
    expect(tabNodes().map((t) => t.props.label)).toEqual(["Page 2"]);
    await send(dialog(), "submit");
    expect(calls("page.share")).toEqual([{ tab: "t1", conversation: "c_fixlayout", level: "read", duration: "untilStopped" }]);
    expect(dialog().props).toMatchObject({ open: true, busy: false, error: "page.share: no tab t1" });
    expect(tabByLabel("Page 2").props.mark).toBeUndefined();
    expect(note()).toBe("");
  });
});

describe("sharing from a background tab's menu", () => {
  it("shares the tab the menu was opened on, not the active one", async () => {
    const w = world();
    await start(strict(w));
    await rightClick("t2");
    await send(menuItem("Share with an agent…"), "select");
    await send(shell.one("ui-select"), "change", { value: "c_other" });
    await send(dialog(), "submit");
    expect(calls("page.share")).toEqual([{ tab: "t2", conversation: "c_other", level: "read", duration: "untilStopped" }]);
    expect(tabByLabel("Page 2").props.mark).toEqual({ icon: "eye", label: "Shared with Codex · Tests, read only" });
    expect(tabByLabel("Page 1").props.mark).toBeUndefined();
    // The active tab stays the one shown: no banner for the background tab's share.
    expect(tabByLabel("Page 1").props.current).toBe(true);
    expect(shell.all("ui-chip")).toEqual([]);
  });
});

describe("Close your other tabs from the toolbar's menu", () => {
  it("closes each other tab of the person's, keeps an agent's page and activates nothing", async () => {
    const agent = agentPage("c_fixlayout");
    const w = world({ tabs: [person(1), person(2), person(3), person(4), agent], active: "t3" });
    await start(backend(w));
    await press("Close your other tabs");
    expect(calls("page.tab_close")).toEqual([{ tab: "t1" }, { tab: "t2" }, { tab: "t4" }]);
    expect(calls("page.tab_activate")).toEqual([]);
    expect(tabNodes().map((t) => t.props.label)).toEqual(["Page 3", "serde"]);
    expect(tabByLabel("Page 3").props.current).toBe(true);
  });

  it("goes on closing after one close is refused, and says why", async () => {
    const w = world({ tabs: [person(1), person(2), person(3)] });
    const handlers = backend(w);
    const close = handlers["page.tab_close"];
    await start({ ...handlers, "page.tab_close": (a) => { if (a.tab === "t2") throw new Error("t2 is busy"); return close?.(a); } });
    await press("Close your other tabs");
    expect(calls("page.tab_close")).toEqual([{ tab: "t2" }, { tab: "t3" }]);
    expect(tabNodes().map((t) => t.props.label)).toEqual(["Page 1", "Page 2"]);
    expect(note()).toContain("t2 is busy");
  });
});

describe("shares that end by themselves", () => {
  it("drops the eye badge, the chip and the banner when a read share ends", async () => {
    const w = world({ tabs: [person(1, { shares: [share("read", { duration: "turn" })] }), person(2)] });
    await start(backend(w));
    expect(shell.one("ui-chip").props.icon).toBe("eye");
    if (w.tabs[0]) w.tabs[0].shares = [];
    await reread();
    expect(tabByLabel("Page 1").props.mark).toBeUndefined();
    expect(shell.all("ui-chip")).toEqual([]);
    expect(shell.all("ui-callout")).toEqual([]);
  });

  it("names only the readers left when one of several ends", async () => {
    const w = world({ tabs: [person(1, { shares: [share("read"), share("read", { conversation: "c_other", duration: "turn" })] })] });
    await start(backend(w));
    expect(shell.one("ui-callout").props.title).toBe("Shared with Claude · Fix layout, Codex · Tests");
    if (w.tabs[0]) w.tabs[0].shares = [share("read")];
    await reread();
    expect(shell.one("ui-callout").props.title).toBe("Shared with Claude · Fix layout");
    expect(tabByLabel("Page 1").props.mark).toEqual({ icon: "eye", label: "Shared with Claude · Fix layout, read only" });
  });

  it("follows a background tab's share ending, leaving the shown tab's banner", async () => {
    const w = world({ tabs: [person(1, { shares: [share("control")] }), person(2, { shares: [share("read", { conversation: "c_other" })] })] });
    await start(backend(w));
    expect(tabByLabel("Page 2").props.mark).toMatchObject({ icon: "eye" });
    if (w.tabs[1]) w.tabs[1].shares = [];
    await reread();
    expect(tabByLabel("Page 2").props.mark).toBeUndefined();
    expect(shell.one("ui-callout").props.title).toBe("Claude · Fix layout can control this page");
  });

  it("drops Stop sharing from the menu once the share ended", async () => {
    const w = world({ tabs: [person(1, { shares: [share("read")] })] });
    await start(backend(w));
    if (w.tabs[0]) w.tabs[0].shares = [];
    await reread();
    await rightClick("t1");
    expect(shell.all("ui-menu-item").map((i) => i.props.label)).not.toContain("Stop sharing");
  });
});
