// The Browser tab's tab menu, the share dialog and the banner of a shared tab or a tab an agent
// controls: the person always keeps the page, and only they upgrade or end a share.

import { describe, expect, it } from "vitest";
import type { Node } from "./fakeShell.ts";
import { agentPage, backend, calls, dialog, list, lifecycle, menu, menuItem, page, person, press, rightClick, send, settled, share, shareWorld as world, shell, start, strip, tabByLabel } from "./harness.ts";

lifecycle();

const agent = agentPage("c_fixlayout");

describe("the window's layout", () => {
  it("adds no padding of its own, and no box around a part that may be empty: only the page takes the room left", async () => {
    await start(backend(world()));
    const stacks = shell.all("ui-stack");
    expect(stacks).toHaveLength(1);
    expect(stacks[0]?.children.map((id) => shell.nodes.get(id)?.tag)).toEqual(["ui-tabs", "ui-row", "ui-browser"]);
    for (const key of ["pad", "padInline", "padBlock"]) expect(stacks[0]?.props).not.toHaveProperty(key);
  });
});

describe("a tab's right-click menu", () => {
  it("opens at the pointer with Reload, Duplicate, Share, Close and Close your other tabs", async () => {
    await start(backend(world()));
    await rightClick("t2");
    expect(menu().props).toMatchObject({ open: true, at: { x: 40, y: 30 }, label: "Tab actions" });
    expect(shell.all("ui-menu-item").map((i) => i.props.label)).toEqual(["Reload", "Duplicate", "Share with an agent…", "Close", "Close your other tabs"]);
  });

  it("opens nothing for a tab that is not listed, or with no tab named", async () => {
    await start(backend(world()));
    await rightClick("t9");
    await send(strip(), "contextmenu", { x: 1, y: 1, via: "key" });
    expect(shell.all("ui-menu")).toEqual([]);
  });

  it("reloads the tab it names, not the active one", async () => {
    await start(backend(world()));
    await rightClick("t2");
    await send(menuItem("Reload"), "select");
    expect(calls("page.navigate")).toEqual([{ action: "reload", tab: "t2" }]);
    expect(shell.all("ui-menu")).toEqual([]);
  });

  it("duplicates, and closes", async () => {
    await start(backend(world()));
    await rightClick("t2");
    await send(menuItem("Duplicate"), "select");
    expect(calls("page.tab_duplicate")).toEqual([{ tab: "t2" }]);
    await rightClick("t2");
    await send(menuItem("Close"), "select");
    expect(calls("page.tab_close")).toEqual([{ tab: "t2" }]);
  });

  it("closes the other tabs and keeps the one it names, activating it", async () => {
    const w = world({ tabs: [person(1), person(2), person(3), agent] });
    await start(backend(w, { "page.tab_close": (a) => { w.tabs = w.tabs.filter((t) => t.id !== a.tab); return list(w); } }));
    await rightClick("t2");
    await send(menuItem("Close your other tabs"), "select");
    expect(calls("page.tab_close")).toEqual([{ tab: "t1" }, { tab: "t3" }]);
    expect(calls("page.tab_activate")).toEqual([{ tab: "t2" }]);
    expect(tabByLabel("Page 2").props.current).toBe(true);
  });

  it("disables Close your other tabs for the only tab, and Share for a page that is not a web page", async () => {
    await start(backend(world({ tabs: [person(1, { url: "about:blank", title: "Blank" })] })));
    await rightClick("t1");
    expect(menuItem("Close your other tabs").props.disabled).toBe(true);
    expect(menuItem("Share with an agent…").props.disabled).toBe(true);
  });

  it("lets an agent's page be closed only: it is the agent's to drive", async () => {
    await start(backend(world({ tabs: [person(1), agent] })));
    await rightClick(agent.id);
    expect(menuItem("Reload").props.disabled).toBe(true);
    expect(menuItem("Duplicate").props.disabled).toBe(true);
    expect(menuItem("Share with an agent…").props.disabled).toBe(true);
    expect(menuItem("Close").props.disabled).toBeUndefined();
  });

  it("goes when it closes by itself", async () => {
    await start(backend(world()));
    await rightClick("t1");
    await send(menu(), "close", { reason: "outside" });
    expect(shell.all("ui-menu")).toEqual([]);
    await send(strip(), "contextmenu", { key: "t1", x: 1, y: 2, via: "mouse" });
    expect(shell.all("ui-menu")).toHaveLength(1);
  });

  it("offers Stop sharing on a shared tab", async () => {
    await start(backend(world({ tabs: [person(1, { shares: [share("read")] }), person(2)] })));
    await rightClick("t1");
    await send(menuItem("Stop sharing"), "select");
    expect(calls("page.unshare")).toEqual([{ tab: "t1" }]);
    expect(tabByLabel("Page 1").props.mark).toBeUndefined();
  });
});

describe("the share dialog", () => {
  async function opened(): Promise<void> {
    await start(backend(world()));
    await rightClick("t1");
    await send(menuItem("Share with an agent…"), "select");
  }
  const radios = () => shell.all("ui-radio-group");

  it("asks for a conversation, an access level and a duration, with read only until stopped chosen", async () => {
    await opened();
    expect(dialog().props).toMatchObject({ open: true, title: "Share this tab with an agent", submitLabel: "Share read only", cancelLabel: "Cancel" });
    expect(shell.one("ui-select").props.value).toBe("c_fixlayout");
    expect((shell.one("ui-select").props.options as { label: string }[]).map((o) => o.label)).toEqual(["Claude · Fix layout", "Codex · Tests"]);
    expect(radios().map((r) => r.props.value)).toEqual(["read", "untilStopped"]);
    expect(shell.text(dialog())).toContain("signed-in browser profile");
  });

  it("shares at the level and duration chosen with the conversation chosen", async () => {
    await opened();
    await send(shell.one("ui-select"), "change", { value: "c_other" });
    await send(radios()[0] as Node, "change", { value: "control" });
    expect(dialog().props.submitLabel).toBe("Share with control");
    await send(radios()[1] as Node, "change", { value: "turn" });
    await send(dialog(), "submit");
    expect(calls("page.share")).toEqual([{ tab: "t1", conversation: "c_other", level: "control", duration: "turn" }]);
    expect(shell.all("ui-form-dialog")).toEqual([]);
    expect(tabByLabel("Page 1").props.mark).toMatchObject({ icon: "bot" });
  });

  it("shows the refusal and stays open", async () => {
    await start(backend(world(), { "page.share": () => { throw new Error("browser.share: the tab is closed"); } }));
    await press("Share with an agent…");
    await send(dialog(), "submit");
    expect(dialog().props.error).toBe("browser.share: the tab is closed");
    expect(dialog().props.busy).toBe(false);
  });

  // The core's words are the agents' (crates/papote-core/src/plugin/browser/access.rs): the dialog says them plainly, naming who.
  const controlled = "browser.share: another conversation controls t1; ask again once it has released it";

  it("names the conversation that controls the tab when control is refused, and what to do", async () => {
    const w = world({ tabs: [person(1, { shares: [share("control")] }), person(2)] });
    await start(backend(w, { "page.share": () => { throw new Error(controlled); } }));
    await press("Share with an agent…");
    await send(shell.one("ui-select"), "change", { value: "c_other" });
    await send(dialog(), "submit");
    expect(dialog().props.error).toBe("Claude · Fix layout controls this tab. Stop its share first, or share read only.");
  });

  it("says another conversation controls the tab when the list does not say which", async () => {
    await start(backend(world(), { "page.share": () => { throw new Error(controlled); } }));
    await press("Share with an agent…");
    await send(dialog(), "submit");
    expect(dialog().props.error).toBe("Another conversation controls this tab. Stop its share first, or share read only.");
  });

  it("closes on Cancel", async () => {
    await opened();
    await send(dialog(), "close", { reason: "button" });
    expect(shell.all("ui-form-dialog")).toEqual([]);
  });

  it("offers the conversations the tabs know when the backend lists none, and says why there are no titles", async () => {
    await start(backend(world({ tabs: [person(1), agent], conversations: [] }), { "page.conversations": () => { throw new Error("no method"); } }));
    await press("Share with an agent…");
    // Its title unknown (the list failed), not empty: review M3.
    expect(shell.one("ui-select").props.options).toEqual([{ value: "c_fixlayout", label: "Conversation …layout" }]);
    expect(shell.text(dialog())).toContain("Conversation titles can't be read right now: no method");
    expect(shell.text(dialog())).not.toContain("capability:conversations.read");
  });

  it("names the missing permission when the listing is refused for want of the grant", async () => {
    const refused = () => { throw new Error("conversation.list: plugin browser is not granted the workspace's conversations"); };
    await start(backend(world({ tabs: [person(1), agent], conversations: [] }), { "page.conversations": refused }));
    await press("Share with an agent…");
    expect(shell.text(dialog())).toContain("the Browser plugin lacks the permission to list conversations. Grant `capability:conversations.read` in the plugin's settings.");
  });

  it("shows no note when the conversations are listed, and an empty title is not a bare id", async () => {
    await start(backend(world({ conversations: [{ id: "c_fixlayout", title: "Fix layout" }, { id: "c_brandnew", title: "" }] })));
    await press("Share with an agent…");
    expect((shell.one("ui-select").props.options as { label: string }[]).map((o) => o.label)).toEqual(["Fix layout", "Untitled conversation (…andnew)"]);
    expect(shell.text(dialog())).not.toContain("Conversation titles can't be read");
  });

  it("says there is no one to share with, and cannot submit", async () => {
    await start(backend(world({ conversations: [] })));
    await press("Share with an agent…");
    expect(shell.all("ui-select")).toEqual([]);
    expect(shell.text(dialog())).toContain("No conversation to share with yet");
    expect(dialog().props.submitDisabled).toBe(true);
    await send(dialog(), "submit");
    expect(calls("page.share")).toEqual([]);
  });
});

describe("a tab shared read only", () => {
  const readTab = () => world({ tabs: [person(1, { shares: [share("read")] }), person(2)] });
  const banner = () => shell.one("ui-callout");

  it("shows the eye badge, the chip and the banner with Allow control and Stop sharing", async () => {
    await start(backend(readTab()));
    // The strip's mark is the eye alone, so the title keeps its room; its name, the chip and the banner say who.
    expect(tabByLabel("Page 1").props.mark).toEqual({ icon: "eye", label: "Shared with Claude · Fix layout, read only" });
    expect(shell.one("ui-chip").props).toMatchObject({ icon: "eye", label: "Claude · Fix layout · read only" });
    expect(banner().props).toMatchObject({ tone: "primary", title: "Shared with Claude · Fix layout" });
    expect(shell.text(banner())).toContain("read only, until you stop sharing");
    expect(shell.all("ui-button").map((b) => shell.text(b))).toEqual(["Allow Claude · Fix layout to control", "Stop sharing with Claude · Fix layout"]);
  });

  it("upgrades to control only when the person presses Allow control", async () => {
    await start(backend(readTab()));
    await send(shell.byText("ui-button", "Allow Claude · Fix layout to control"), "press");
    expect(calls("page.share")).toEqual([{ tab: "t1", conversation: "c_fixlayout", level: "control", duration: "untilStopped" }]);
    expect(shell.one("ui-callout").props.title).toBe("Claude · Fix layout can control this page");
    expect(shell.all("ui-button").map((b) => shell.text(b))).toEqual(["Stop sharing with Claude · Fix layout"]);
  });

  it("ends the share with Stop sharing", async () => {
    await start(backend(readTab()));
    await send(shell.byText("ui-button", "Stop sharing with Claude · Fix layout"), "press");
    expect(calls("page.unshare")).toEqual([{ tab: "t1" }]);
    expect(shell.all("ui-callout")).toEqual([]);
    expect(shell.all("ui-chip")).toEqual([]);
  });

  it("says a turn share lasts for the turn", async () => {
    await start(backend(world({ tabs: [person(1, { shares: [share("read", { duration: "turn" })] })] })));
    expect(shell.text(banner())).toContain("for this turn");
  });

  it("names every reader", async () => {
    await start(backend(world({ tabs: [person(1, { shares: [share("read"), share("read", { conversation: "c_other" })] })] })));
    expect(banner().props.title).toBe("Shared with Claude · Fix layout, Codex · Tests");
  });

  it("offers Stop sharing in the toolbar's menu too", async () => {
    await start(backend(readTab()));
    await press("Stop sharing");
    expect(calls("page.unshare")).toEqual([{ tab: "t1" }]);
  });
});

describe("a tab under an agent's control", () => {
  const controlled = () => world({ tabs: [person(1, { shares: [share("control")] }), person(2)] });

  it("says who can control the page, with only Stop sharing, and locks nothing", async () => {
    await start(backend(controlled()));
    const banner = shell.one("ui-callout");
    expect(banner.props.title).toBe("Claude · Fix layout can control this page");
    expect(shell.text(banner)).toContain("On localhost:5171");
    expect(shell.text(banner)).toContain("never blocked");
    expect(shell.all("ui-button").map((b) => shell.text(b))).toEqual(["Stop sharing with Claude · Fix layout"]);
    expect(shell.one("ui-chip").props).toMatchObject({ icon: "bot", label: "Claude · Fix layout · control" });
    expect(tabByLabel("Page 1").props.mark).toEqual({ icon: "bot", label: "Claude · Fix layout can control this tab" });
    // The person keeps the page: it is theirs, with the bar and the buttons on and no take-over.
    expect(page().props.page).toEqual({ tab: 1 });
    expect(page().props.takeOver).toBeUndefined();
    expect(shell.one("ui-icon-button", { label: "Reload" }).props.icon).toBe("rotate-cw");
    expect(shell.one("ui-text-field", { label: "Address" }).props.disabled).toBe(false);
  });

  it("stops sharing and the banner goes", async () => {
    await start(backend(controlled()));
    await send(shell.byText("ui-button", "Stop sharing with Claude · Fix layout"), "press");
    expect(calls("page.unshare")).toEqual([{ tab: "t1" }]);
    expect(shell.all("ui-callout")).toEqual([]);
  });

  it("follows the share as the agent's control ends by itself", async () => {
    const w = controlled();
    await start(backend(w));
    const first = w.tabs[0];
    if (first) first.shares = [];
    shell.shown(false);
    shell.shown(true);
    await settled();
    expect(shell.all("ui-callout")).toEqual([]);
  });

  it("falls back to the site of the address when the share names none", async () => {
    await start(backend(world({ tabs: [person(1, { shares: [share("control", { site: "" })] })] })));
    expect(shell.text(shell.one("ui-callout"))).toContain("On localhost:5171");
  });
});
