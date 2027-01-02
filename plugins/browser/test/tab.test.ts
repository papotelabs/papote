// The Browser tab's window against a stand-in shell and a fake backend: the tab strip, the address
// bar and its buttons, the new-tab page, an agent's tab, a `browser:` link's arrival, and hostile
// addresses and answers. The page itself is the shell's `ui-browser` (a screencast that never
// starts is a `live` that never arrives).

import { describe, expect, it, vi } from "vitest";
import { agentPage, at, backend, button, calls, field, lifecycle, note, noteNode, opened, page, person, press, send, settled, shell, start, strip, tabByLabel, tabNodes, type World } from "./harness.ts";

lifecycle();

const world = (over: Partial<World> = {}): World => ({ tabs: [person(1), person(2)], active: "t1", ...over });

describe("the tab strip", () => {
  it("draws a tab for each page, the active one current, closable, with its title", async () => {
    await start(backend(world()));
    expect(strip().props.label).toBe("Browser tabs");
    expect(tabNodes().map((t) => t.props.label)).toEqual(["Page 1", "Page 2"]);
    expect(tabByLabel("Page 1").props).toMatchObject({ key: "t1", current: true, closable: true, icon: "globe" });
    expect(tabByLabel("Page 2").props.current).toBe(false);
    expect(page().props.page).toEqual({ tab: 1 });
  });

  it("names a tab by its host without a title, and an empty one New tab", async () => {
    await start(backend(world({ tabs: [person(1, { title: "" }), person(2, { url: "about:blank", title: "" })] })));
    expect(tabNodes().map((t) => t.props.label)).toEqual(["localhost:5171", "New tab"]);
  });

  it("shows a spinner in place of the icon of a loading tab, and Stop for the active one", async () => {
    await start(backend(world({ tabs: [person(1, { loading: true }), person(2)] })));
    expect(tabByLabel("Page 1").props.icon).toBe("loader-circle");
    expect(button("Stop").icon).toBe("x");
  });

  it("activates the tab chosen, and the page follows it", async () => {
    await start(backend(world()));
    await send(strip(), "select", { key: "t2" });
    expect(calls("page.tab_activate")).toEqual([{ tab: "t2" }]);
    expect(tabByLabel("Page 2").props.current).toBe(true);
    expect(page().props.page).toEqual({ tab: 2 });
  });

  it("closes a tab and opens a new one", async () => {
    await start(backend(world()));
    await send(strip(), "close", { key: "t2" });
    expect(calls("page.tab_close")).toEqual([{ tab: "t2" }]);
    expect(tabNodes().map((t) => t.props.label)).toEqual(["Page 1"]);
    await send(strip(), "add");
    expect(calls("page.tab_new")).toHaveLength(1);
    expect(tabNodes()).toHaveLength(2);
    expect(tabNodes().at(-1)?.props.current).toBe(true);
  });

  it("keeps many tabs in one strip and follows the list when it changes", async () => {
    const many = Array.from({ length: 14 }, (_, i) => person(i + 1));
    await start(backend(world({ tabs: many })));
    expect(tabNodes()).toHaveLength(14);
    // Real tabs in a browser-look strip with its "+", never folded into a dropdown.
    expect(strip().props).toMatchObject({ look: "browser", addLabel: "New tab" });
    expect(strip().props.collapse).toBeUndefined();
    expect(shell.all("ui-select")).toEqual([]);
  });

  it("reads the list again each second and when shown again, and stops when hidden or disposed", async () => {
    vi.useFakeTimers();
    const w = world();
    await start(backend(w));
    const reads = () => calls("page.tabs").length;
    const before = reads();
    w.tabs = [...w.tabs, person(3)];
    await vi.advanceTimersByTimeAsync(1000);
    await vi.waitFor(() => { expect(tabNodes()).toHaveLength(3); });
    shell.shown(false);
    await settled();
    const hidden = reads();
    await vi.advanceTimersByTimeAsync(5000);
    expect(reads()).toBe(hidden);
    shell.shown(true);
    await vi.waitFor(() => { expect(reads()).toBeGreaterThan(hidden); });
    expect(reads()).toBeGreaterThan(before);
    shell.dispose();
    await settled();
    const disposed = reads();
    await vi.advanceTimersByTimeAsync(5000);
    expect(reads()).toBe(disposed);
  });

  it("names the failure when the tabs cannot be read, and clears it when they can", async () => {
    let fail = true;
    const handlers = backend(world(), { "page.tabs": () => { if (fail) throw new Error("no core"); return { tabs: [person(1)], active: "t1" }; } });
    await start(handlers);
    expect(note()).toContain("The tabs could not be read: no core");
    expect(noteNode().props.tone).toBe("danger");
    fail = false;
    shell.shown(false);
    await settled();
    shell.shown(true);
    await settled();
    expect(note()).toBe("");
  });

  it("says so when the list is not a tab list", async () => {
    await start(backend(world(), { "page.tabs": () => ({ tabs: "none" }) }));
    expect(note()).toContain("not a tab list");
  });

  it("says so when an action answers something else than a tab list", async () => {
    await start(backend(world(), { "page.tab_close": () => 3 }));
    await send(strip(), "close", { key: "t2" });
    expect(note()).toContain("page.tab_close: not a tab list");
  });

  it("shows a failed action's words", async () => {
    await start(backend(world(), { "page.tab_activate": () => { throw new Error("refused"); } }));
    await send(strip(), "select", { key: "t2" });
    expect(note()).toContain("refused");
  });
});

// What the new-tab page draws, its recent sites and the bar's focus: tabPages.test.ts.
describe("the new-tab page", () => {
  it("opens a first tab when there is none, and a typed address opens a page in it", async () => {
    await start(backend(world({ tabs: [], active: null })));
    expect(calls("page.tab_new")).toHaveLength(1);
    expect(tabNodes().map((t) => t.props.label)).toEqual(["New tab"]);
    expect(shell.all("ui-browser")).toEqual([]);
    await send(field(), "submit", { value: "docs.rs" });
    expect(calls("page.open")).toEqual([{ url: "docs.rs", tab: "t100" }]);
  });

  it("asks for a first tab once, so a refusal does not loop, and again after the last tab closes", async () => {
    vi.useFakeTimers();
    let refuse = true;
    const w = world({ tabs: [], active: null });
    const handlers = backend(w);
    const create = handlers["page.tab_new"] as (a: Record<string, unknown>) => unknown;
    await start({ ...handlers, "page.tab_new": (a) => { if (refuse) throw new Error("too many tabs"); return create(a); } });
    await vi.advanceTimersByTimeAsync(3000);
    expect(calls("page.tab_new")).toHaveLength(1);
    expect(note()).toContain("too many tabs");
    refuse = false;
    await send(shell.one("ui-tabs"), "add");
    expect(tabNodes()).toHaveLength(1);
    await send(strip(), "close", { key: "t100" });
    expect(calls("page.tab_new")).toHaveLength(3);
    expect(tabNodes()).toHaveLength(1);
  });

  it("offers Retry on the tabs' failure, and reads them again", async () => {
    let fail = true;
    await start(backend(world(), { "page.tabs": () => { if (fail) throw new Error("no core"); return { tabs: [person(1)], active: "t1" }; } }));
    expect(tabNodes()).toEqual([]);
    fail = false;
    await send(shell.byText("ui-button", "Retry"), "press");
    expect(note()).toBe("");
    expect(tabNodes().map((t) => t.props.label)).toEqual(["Page 1"]);
  });

  it("gives way to the page once the tab has an address", async () => {
    const w = world({ tabs: [person(1, { url: "about:blank", title: "" })] });
    await start(backend(w));
    expect(shell.all("ui-browser")).toEqual([]);
    const tab = w.tabs[0];
    if (tab) tab.url = "http://localhost:5171/";
    shell.shown(false);
    shell.shown(true);
    await settled();
    expect(page().props.page).toEqual({ tab: 1 });
    expect(shell.all("ui-empty")).toEqual([]);
  });
});

describe("the address bar", () => {
  it("opens what is typed, trimmed, in the active tab, and follows the page's address", async () => {
    const w = world();
    // The page the open reaches: the tab list that follows names it.
    await start(backend(w, { "page.open": () => { const tab = w.tabs[0]; if (tab) tab.url = "https://docs.rs/"; return {}; } }));
    await send(field(), "submit", { value: "  docs.rs  " });
    expect(calls("page.open")).toEqual([{ url: "docs.rs", tab: "t1" }]);
    expect(field().props.value).toBe("https://docs.rs/");
  });

  it("keeps what the person is typing when the page moves", async () => {
    await start(backend(world(), { "page.history": () => at("http://moved.test/") }));
    await send(field(), "input", { value: "docs.r" });
    await send(page(), "live", { live: true });
    expect(calls("page.history")).not.toEqual([]);
    expect(field().props.value).toBe("http://localhost:5171/");
  });

  it("opens nothing for an empty address", async () => {
    await start(backend(world()));
    await send(field(), "submit", { value: "   " });
    expect(opened()).toEqual([]);
  });

  it("marks the site: local, secure, not secure", async () => {
    const w = world({ tabs: [person(1), person(2, { url: "https://docs.rs/" }), person(3, { url: "http://example.org/" })] });
    await start(backend(w));
    const badge = () => shell.text(shell.one("ui-badge"));
    expect(badge()).toBe("Local");
    await send(strip(), "select", { key: "t2" });
    expect(badge()).toBe("Secure");
    expect(shell.one("ui-badge").props.icon).toBe("lock");
    await send(strip(), "select", { key: "t3" });
    expect(badge()).toBe("Not secure");
  });

  it.each(["javascript:alert(1)", "file:///C:/Windows/win.ini", "data:text/html,<script>1</script>", "javascript://%0aalert(1)"])(
    "refuses %s in the view: no open call, the note says why, the tab is not busy",
    async (url) => {
      await start(backend(world()));
      await send(field(), "submit", { value: url });
      expect(opened()).toEqual([]);
      expect(note()).toContain("does not open in the Browser tab");
      expect(noteNode().props.tone).toBe("danger");
      expect(button("Reload").label).toBe("Reload");
      expect(() => button("Stop")).toThrow();
    },
  );

  it("shows a very long failure as text", async () => {
    await start(backend(world(), { "page.open": () => { throw new Error("x".repeat(50_000)); } }));
    await send(field(), "submit", { value: "a.test" });
    expect(note().startsWith("x".repeat(50_000))).toBe(true);
  });
});

describe("the buttons", () => {
  async function live(history = at("http://localhost:5171/", { canGoBack: true, canGoForward: true })): Promise<void> {
    await start(backend(world(), { "page.history": () => history }));
    await send(page(), "live", { live: true });
  }

  it("are off until the page is live", async () => {
    await start(backend(world()));
    expect(button("Back").disabled).toBe(true);
    expect(button("Reload").disabled).toBe(true);
  });

  it("enable Back and Forward when the page can go there, and send each action to the tab", async () => {
    await live();
    expect(button("Back").disabled).toBe(false);
    expect(button("Forward").disabled).toBe(false);
    await press("Back");
    await press("Forward");
    await press("Reload");
    expect(calls("page.navigate")).toEqual([
      { action: "back", tab: "t1" },
      { action: "forward", tab: "t1" },
      { action: "reload", tab: "t1" },
    ]);
  });

  it("turns Reload into Stop while a call runs", async () => {
    let release: (v: unknown) => void = () => undefined;
    await start(backend(world(), { "page.history": () => at("http://a.test/"), "page.navigate": () => new Promise((r) => { release = r; }) }));
    await send(page(), "live", { live: true });
    shell.event(shell.one("ui-icon-button", { label: "Reload" }), "press");
    await vi.waitFor(() => { expect(button("Stop").icon).toBe("x"); });
    release(at("http://a.test/b"));
    await settled();
    expect(button("Reload").icon).toBe("rotate-cw");
    expect(field().props.value).toBe("http://a.test/b");
  });

  it("send Stop to a loading page", async () => {
    await start(backend(world({ tabs: [person(1, { loading: true })] })));
    await send(page(), "live", { live: true });
    await press("Stop");
    expect(calls("page.navigate")).toEqual([{ action: "stop", tab: "t1" }]);
  });

  it("show a failed navigation's words", async () => {
    await live();
    shell.handlers["page.navigate"] = () => { throw new Error("page closed"); };
    await press("Back");
    expect(note()).toContain("page closed");
  });

  it("go off when the page goes away", async () => {
    await live();
    await send(page(), "live", { live: false });
    expect(button("Back").disabled).toBe(true);
  });

  it("keep the tab's actions in the overflow menu", async () => {
    await start(backend(world()));
    // Back, Forward and Reload first, the address taking the room, the menu last; no dropdown of tabs.
    const parentOf = (id: string) => [...shell.nodes.values()].find((n) => n.children.includes(id));
    const group = parentOf(shell.one("ui-text-field", { label: "Address" }).id);
    const flat = (ids: readonly string[]): string[] => ids.map((id) => shell.nodes.get(id)).flatMap((n) => (n?.tag === "ui-icon-button" ? [String(n.props.label)] : n?.tag === "ui-text-field" ? ["address"] : n?.id === group?.id ? flat(n?.children ?? []) : ["-"]));
    expect(flat(parentOf(group?.id ?? "")?.children ?? [])).toEqual(["Back", "Forward", "Reload", "-", "address", "-", "More actions"]);
    expect(shell.all("ui-page-toolbar")).toEqual([]);
    expect(shell.all("ui-badge").map((b) => shell.text(b))).toEqual(["Local"]);
    await send(shell.one("ui-icon-button", { label: "More actions" }), "press");
    expect(shell.all("ui-menu-item").map((i) => i.props.label)).toEqual(["Reload", "Duplicate", "Share with an agent…", "Close", "Close your other tabs"]);
    expect(shell.one("ui-menu").props.anchor).toBe(shell.one("ui-icon-button", { label: "More actions" }).id);
    await send(shell.one("ui-menu"), "close", { reason: "escape" });
    await press("Duplicate");
    expect(calls("page.tab_duplicate")).toEqual([{ tab: "t1" }]);
    await press("Close");
    expect(calls("page.tab_close")).toEqual([{ tab: "t1" }]);
  });
});

describe("following the page", () => {
  it("reads the active page's history each second while shown", async () => {
    vi.useFakeTimers();
    let url = "http://a.test/";
    await start(backend(world(), { "page.history": () => at(url) }));
    await send(page(), "live", { live: true });
    const reads = () => calls("page.history").length;
    const before = reads();
    url = "http://a.test/clicked";
    await vi.advanceTimersByTimeAsync(1000);
    await vi.waitFor(() => { expect(reads()).toBeGreaterThan(before); });
    await vi.waitFor(() => { expect(field().props.value).toBe("http://a.test/clicked"); });
    expect(calls("page.history").every((a) => a.tab === "t1")).toBe(true);
  });

  it("drops a poll's answer that arrives after a newer poll's", async () => {
    const held: ((url: string) => void)[] = [];
    let hold = false;
    await start(backend(world(), {
      "page.history": () => (hold ? new Promise((resolve) => { held.push((url) => resolve(at(url))); }) : at("http://a.test/")),
    }));
    hold = true;
    shell.event(page(), "live", { live: true });
    await vi.waitFor(() => { expect(held).toHaveLength(1); });
    shell.event(page(), "live", { live: true });
    await vi.waitFor(() => { expect(held).toHaveLength(2); });
    held[1]?.("http://a.test/newer");
    await vi.waitFor(() => { expect(field().props.value).toBe("http://a.test/newer"); });
    held[0]?.("http://a.test/older");
    await settled();
    expect(field().props.value).toBe("http://a.test/newer");
  });

  it("drops an answer for a tab that is no longer shown", async () => {
    let release: (h: unknown) => void = () => undefined;
    let hold = false;
    await start(backend(world(), { "page.history": () => (hold ? new Promise((r) => { release = r; }) : at("http://localhost:5172/")) }));
    hold = true;
    shell.event(page(), "live", { live: true });
    await vi.waitFor(() => { expect(calls("page.history")).toHaveLength(1); });
    hold = false;
    shell.event(strip(), "select", { key: "t2" });
    await vi.waitFor(() => { expect(page().props.page).toEqual({ tab: 2 }); });
    release(at("http://stale.test/"));
    await settled();
    expect(field().props.value).not.toBe("http://stale.test/");
  });

  it("ignores a read that fails: the stream says the page closed", async () => {
    await start(backend(world(), { "page.history": () => { throw new Error("closed"); } }));
    await send(page(), "live", { live: true });
    expect(note()).not.toContain("closed");
  });
});

describe("an agent's tab", () => {
  const agent = agentPage();

  it("is a tab with a robot badge naming the agent, watched read-only", async () => {
    await start(backend(world({ tabs: [person(1), agent], conversations: [{ id: agent.id, title: "Fix layout" }] })));
    const tab = tabByLabel("serde");
    expect(tab.props.icon).toBe("bot");
    expect(tab.props.mark).toMatchObject({ icon: "bot", text: "Fix layout", label: "Opened by an agent: Fix layout" });
    await send(strip(), "select", { key: agent.id });
    expect(calls("page.tab_activate")).toEqual([]);
    expect(page().props.page).toEqual({ conversation: agent.id });
    expect(page().props.takeOver).toBeUndefined();
    expect(field().props.value).toBe("https://docs.rs/serde");
    expect(field().props.disabled).toBe(true);
    expect(shell.one("ui-callout").props.title).toBe("Fix layout's page");
    await send(field(), "submit", { value: "evil.test" });
    expect(opened()).toEqual([]);
    await send(shell.one("ui-icon-button", { label: "Back" }), "press");
    expect(calls("page.navigate")).toEqual([]);
  });

  it("is named as a conversation with its short id when no title is known", async () => {
    await start(backend(world({ tabs: [person(1), agent] }), { "page.conversations": () => { throw new Error("no method"); } }));
    expect(tabByLabel("serde").props.mark).toMatchObject({ text: "Conversation …123def" });
  });

  it("goes back to the person's tab on a select, and when the agent's page closes", async () => {
    const w = world({ tabs: [person(1), agent] });
    await start(backend(w));
    await send(strip(), "select", { key: agent.id });
    await send(strip(), "select", { key: "t1" });
    expect(page().props.page).toEqual({ tab: 1 });
    await send(strip(), "select", { key: agent.id });
    w.tabs = [person(1)];
    shell.shown(false);
    shell.shown(true);
    await settled();
    expect(page().props.page).toEqual({ tab: 1 });
  });

  it("shows no tab for the agent's page a select names that is gone", async () => {
    await start(backend(world()));
    await send(strip(), "select", { key: "c_gone" });
    expect(page().props.page).toEqual({ tab: 1 });
  });
});

describe("a browser: link's arrival", () => {
  const agent = agentPage();

  it("puts the whole address it carries in the bar, clears the query, and opens it only on Enter", async () => {
    const url = "http://localhost:8080/admin/delete?id=7";
    await start(backend(world()), { open: url });
    expect(opened()).toEqual([]);
    expect(field().props.value).toBe(url);
    expect(note()).toContain("press Enter to open it");
    expect(shell.navigations()).toMatchObject([{ t: "navigate", query: {}, replace: true }]);
    await send(field(), "submit", { value: url });
    expect(opened()).toEqual([url]);
    expect(note()).not.toContain("press Enter to open it");
  });

  it("keeps the asked address in the bar while the page moves", async () => {
    await start(backend(world()), { open: "https://docs.rs/serde" });
    await send(page(), "live", { live: true });
    expect(field().props.value).toBe("https://docs.rs/serde");
  });

  it("follows a later context, leaving an agent's tab for the person's", async () => {
    await start(backend(world({ tabs: [person(1), agent] })), { agent: agent.id });
    expect(page().props.page).toEqual({ conversation: agent.id });
    shell.context({ open: "http://localhost:3000/" });
    await settled();
    expect(opened()).toEqual([]);
    expect(field().props.value).toBe("http://localhost:3000/");
    expect(page().props.page).toEqual({ tab: 1 });
  });

  it("activates the agent's tab a link names", async () => {
    await start(backend(world({ tabs: [person(1), agent] })), { agent: agent.id });
    expect(page().props.page).toEqual({ conversation: agent.id });
    expect(tabByLabel("serde").props.current).toBe(true);
  });

  it("says so when the agent a link names has no open page", async () => {
    await start(backend(world()), { agent: "c_gone" });
    expect(note()).toContain("That agent has no open page now.");
    expect(shell.navigations()).toHaveLength(1);
  });

  it("says so too when that link comes later, and clears the address", async () => {
    await start(backend(world()));
    shell.context({ agent: "c_gone" });
    await settled();
    expect(note()).toContain("That agent has no open page now.");
    expect(shell.navigations()).toMatchObject([{ query: {}, replace: true }]);
  });

  it("falls back silently to the person's tab when the address the view kept names an agent's page gone since", async () => {
    await start(backend(world()), { agent: "c_gone", kept: "1" });
    expect(note()).toBe("");
    expect(page().props.page).toEqual({ tab: 1 });
    expect(shell.navigations()).toMatchObject([{ query: {}, replace: true }]);
  });

  it.each([{ open: "javascript:alert(1)" }, { open: "file:///etc/passwd" }, { open: "data:text/html,x" }, { open: "https://a b/" }, { agent: "../x" }, { open: 5 }, {}])(
    "asks nothing of the query %j",
    async (query) => {
      await start(backend(world()), query);
      expect(opened()).toEqual([]);
      expect(shell.navigations()).toEqual([]);
    },
  );
});

describe("the locale", () => {
  it("is applied to the window without losing its tabs", async () => {
    await start(backend(world()));
    shell.post({ t: "init", api: 1, slot: "shell.tab", context: { tab: "browser", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "fr", size: "wide" });
    await settled();
    expect(tabNodes()).toHaveLength(2);
    expect(shell.refused).toEqual([]);
  });
});
