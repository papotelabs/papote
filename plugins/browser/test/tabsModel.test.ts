// The tabs' model (views/tabsModel.ts, views/chromeModel.ts): the list is checked at the boundary,
// and the strip, the site mark and the share's params follow from it.

import { describe, expect, it } from "vitest";
import { navButtons, siteMark, stripTabs } from "../views/chromeModel.ts";
import { words } from "../views/strings.ts";
import {
  activeOf, agentName, candidates, controllerOf, isNewTab, listFailure, pageProp, readCandidates, readTab, readTabs, recentSites, remember, sameTabs, securityOf, shareParams, sharedWith, tabTitle,
  type Tab,
} from "../views/tabsModel.ts";
import { agentPage, person } from "./harness.ts";

const tab = (over: Partial<Tab> = {}): Tab => ({ id: "t1", page: { tab: 1 }, agent: null, url: "http://localhost:5173/", title: "", loading: false, closed: false, shares: [], loadError: null, ...over });
const w = words("en");

describe("the tab list", () => {
  it("is read from the backend's answer, with the active tab only when it is the person's", () => {
    const read = readTabs({ tabs: [person(1), agentPage("c_x")], active: "t1" });
    expect(read?.tabs.map((t) => [t.id, t.agent])).toEqual([["t1", null], ["c_x", "c_x"]]);
    expect(read?.active).toBe("t1");
    expect(readTabs({ tabs: [person(1)], active: "t9" })?.active).toBeNull();
    expect(readTabs({ tabs: [agentPage("c_x")], active: "c_x" })?.active).toBeNull();
    expect(readTabs({ tabs: [person(1)], active: null })?.active).toBeNull();
  });

  it("leaves out what is not shaped as a tab, and refuses what is no list", () => {
    expect(readTabs({ tabs: [person(1), 3, null, { id: 4 }, { id: "t2" }, { id: "t3", page: { tab: "x" } }], active: null })?.tabs).toHaveLength(1);
    expect(readTabs(null)).toBeNull();
    expect(readTabs({ tabs: "none" })).toBeNull();
    expect(readTabs("x")).toBeNull();
  });

  it("defaults what a tab does not say, and keeps only well-formed shares", () => {
    const t = readTab({ id: "t1", page: { tab: 1 }, shares: [{ conversation: "c_a", level: "control" }, { conversation: "c_b", level: "root" }, { level: "read" }, 3] });
    expect(t).toMatchObject({ url: "", title: "", loading: false, closed: false, agent: null });
    expect(t?.shares).toEqual([{ conversation: "c_a", level: "control", site: "", duration: "untilStopped" }]);
    expect(readTab({ id: "t1", page: { tab: 1 }, shares: "x" })?.shares).toEqual([]);
    expect(readTab({ id: "c_a", page: { conversation: "c_a" } })?.agent).toBe("c_a");
  });

  it("compares by what it draws", () => {
    const a = readTabs({ tabs: [person(1)], active: "t1" });
    const b = readTabs({ tabs: [person(1, { title: "x" })], active: "t1" });
    expect(a && sameTabs(null, a)).toBe(false);
    expect(a && sameTabs(a, a)).toBe(true);
    expect(a && b && sameTabs(a, b)).toBe(false);
    expect(activeOf(a)?.id).toBe("t1");
    expect(activeOf(null)).toBeUndefined();
  });

  it("is a new tab when the person's has no address, and names the page a stream draws", () => {
    expect(isNewTab(undefined)).toBe(true);
    expect(isNewTab(tab({ url: "" }))).toBe(true);
    expect(isNewTab(tab({ url: "about:blank" }))).toBe(true);
    expect(isNewTab(tab())).toBe(false);
    expect(isNewTab(tab({ agent: "c_a", url: "" }))).toBe(false);
    expect(pageProp(undefined)).toBe("person");
    expect(pageProp(tab())).toEqual({ tab: 1 });
  });
});

describe("naming", () => {
  const labels = { newTab: "New tab", agentPage: "An agent's page" };

  it("titles a tab by its title, else its host, else New tab", () => {
    expect(tabTitle(tab({ title: " Docs " }), labels)).toBe("Docs");
    expect(tabTitle(tab(), labels)).toBe("localhost:5173");
    expect(tabTitle(tab({ url: "" }), labels)).toBe("New tab");
    expect(tabTitle(tab({ url: "", agent: "c_a" }), labels)).toBe("An agent's page");
  });

  it("names an agent by its conversation's title, else a short id", () => {
    const fallback = (id: string) => `Untitled conversation (…${id})`;
    expect(agentName("c_0123456789", new Map([["c_0123456789", " Fix "]]), fallback)).toBe("Fix");
    expect(agentName("c_0123456789", new Map([["c_0123456789", "  "]]), fallback)).toBe("Untitled conversation (…456789)");
    expect(agentName("c_0123456789", new Map(), fallback)).toBe("Untitled conversation (…456789)");
  });

  it("tells a missing grant from another failure of the conversation list", () => {
    expect(listFailure("conversation.list: plugin browser is not granted the workspace's conversations")).toBe("denied");
    expect(listFailure("Permission denied")).toBe("denied");
    expect(listFailure("no method")).toBe("other");
  });

  it("lists who a tab is shared with, the controller first", () => {
    const t = tab({ shares: [{ conversation: "c_r", level: "read", site: "", duration: "turn" }, { conversation: "c_c", level: "control", site: "", duration: "turn" }] });
    expect(sharedWith(t, (c) => c.toUpperCase())).toEqual(["C_C", "C_R"]);
    expect(controllerOf(t)?.conversation).toBe("c_c");
    expect(controllerOf(tab())).toBeUndefined();
  });
});

describe("the site mark", () => {
  it("is local, secure, not secure or nothing", () => {
    expect(securityOf("http://localhost:5173/")).toBe("local");
    expect(securityOf("http://127.0.0.1:1/")).toBe("local");
    expect(securityOf("http://[::1]:1/")).toBe("local");
    expect(securityOf("https://docs.rs/")).toBe("secure");
    expect(securityOf("http://example.org/")).toBe("insecure");
    expect(securityOf("about:blank")).toBe("none");
    expect(securityOf("")).toBe("none");
    expect(securityOf("javascript:alert(1)")).toBe("none");
    expect(siteMark("secure")).toMatchObject({ icon: "lock", word: "siteSecure" });
    expect(siteMark("insecure").tone).toBe("warning");
    expect(siteMark("local").word).toBe("siteLocal");
    expect(siteMark("none").word).toBe("siteNone");
  });
});

describe("the new-tab page's recent sites", () => {
  const tabs = [tab({ url: "http://localhost:5173/a" }), tab({ id: "t2", url: "https://docs.rs/x" }), tab({ id: "c", agent: "c_a", url: "https://agent.test/" }), tab({ id: "t3", url: "about:blank" })];

  it("lists each host once, newest first, never an agent's page or a non-web address", () => {
    expect(recentSites(tabs, ["https://github.com/", "http://localhost:5173/old"]).map((s) => s.host)).toEqual(["localhost:5173", "github.com", "docs.rs"]);
    expect(recentSites(tabs, [], new Set(), 1)).toHaveLength(1);
  });

  it("leaves out a host the person removed, even with a tab open on it, and a tab's address that did not load", () => {
    expect(recentSites(tabs, ["https://github.com/"], new Set(["docs.rs", "github.com"])).map((s) => s.host)).toEqual(["localhost:5173"]);
    const down = [...tabs, tab({ id: "t4", url: "http://127.0.0.1:59999/", loadError: "net::ERR_CONNECTION_REFUSED" })];
    expect(recentSites(down, []).map((s) => s.host)).toEqual(["docs.rs", "localhost:5173"]);
  });

  it("remembers where the person's tabs went, newest last, and forgets an address that failed to load", () => {
    const kept = remember(["https://docs.rs/x", "https://old.test/"], tabs);
    expect(kept).toEqual(["https://old.test/", "http://localhost:5173/a", "https://docs.rs/x"]);
    expect(remember(kept, [tab({ url: "https://old.test/", loadError: "net::ERR_NAME_NOT_RESOLVED" })])).toEqual(["http://localhost:5173/a", "https://docs.rs/x"]);
    expect(remember(kept, tabs, 2)).toEqual(["http://localhost:5173/a", "https://docs.rs/x"]);
  });

  it("reads a tab's load error defensively: the engine's code, or none", () => {
    const wire = { id: "t1", page: { tab: 1 } };
    expect(readTab({ ...wire, loadError: "net::ERR_CONNECTION_REFUSED" })?.loadError).toBe("net::ERR_CONNECTION_REFUSED");
    for (const loadError of [undefined, null, "", 3, {}]) expect(readTab({ ...wire, loadError })?.loadError).toBeNull();
  });
});

describe("sharing", () => {
  it("builds the params for a chosen conversation, and none without one", () => {
    expect(shareParams(tab(), { conversation: "c_a", level: "control", duration: "turn" })).toEqual({ tab: "t1", conversation: "c_a", level: "control", duration: "turn" });
    expect(shareParams(tab(), { conversation: "", level: "read", duration: "turn" })).toBeNull();
  });

  it("offers the listed conversations, then the agent pages the list lacks", () => {
    const tabs = [tab({ id: "c_s", agent: "c_s" }), tab({ id: "c_a", agent: "c_a" })];
    const out = candidates([{ id: "c_a", title: "Listed" }], tabs, new Map(), (id) => `Agent ${id}`);
    expect(out).toEqual([{ id: "c_a", title: "Listed" }, { id: "c_s", title: "Agent c_s" }]);
  });

  it("never offers a conversation known only from a share label, as it may be another workspace's", () => {
    const foreign = { conversation: "c_other_ws", level: "read" as const, site: "example.com", duration: "untilStopped" as const };
    const tabs = [tab({ shares: [foreign] }), tab({ id: "c_b", agent: "c_b" })];
    const out = candidates([{ id: "c_a", title: "Listed" }], tabs, new Map(), (id) => `Agent ${id}`);
    expect(out.map((c) => c.id)).toEqual(["c_a", "c_b"]);
    expect(tabs[0]?.shares).toEqual([foreign]);
  });

  it("reads the listed conversations, leaving out rows of another shape", () => {
    expect(readCandidates({ conversations: [{ id: "c_a", title: "A" }, { id: "c_b" }, { title: "x" }, 3] })).toEqual([{ id: "c_a", title: "A" }, { id: "c_b", title: "" }]);
    expect(readCandidates(null)).toEqual([]);
    expect(readCandidates({ conversations: 3 })).toEqual([]);
  });
});

describe("the strip and the toolbar", () => {
  const name = (c: string) => `@${c}`;

  it("gives a loading tab a spinner, an agent's page a robot badge, a shared tab its badge", () => {
    const tabs = [tab({ loading: true }), tab({ id: "c_a", agent: "c_a", url: "https://x.test/" }), tab({ id: "t3", shares: [{ conversation: "c_r", level: "read", site: "", duration: "turn" }] }), tab({ id: "t4", shares: [{ conversation: "c_c", level: "control", site: "", duration: "turn" }] })];
    const out = stripTabs(tabs, "t3", w, name);
    expect(out.map((t) => t.icon)).toEqual(["loader-circle", "bot", "globe", "globe"]);
    expect(out.map((t) => t.current)).toEqual([false, false, true, false]);
    expect(out[1]?.mark).toEqual({ icon: "bot", text: "@c_a", label: "Opened by an agent: @c_a" });
    expect(out[2]?.mark).toMatchObject({ icon: "eye", text: "@c_r" });
    expect(out[3]?.mark).toMatchObject({ icon: "bot", label: "@c_c can control this tab" });
    expect(out[0]?.mark).toBeUndefined();
  });

  it("turns Reload into Stop while busy, and turns each button off when the page cannot go there", () => {
    const busy = navButtons(w, { canBack: true, canForward: false, canReload: true, busy: true });
    expect(busy).toEqual({ back: { disabled: false }, forward: { disabled: true }, reload: { disabled: false, icon: "x", label: "Stop" } });
    expect(navButtons(w, { canBack: false, canForward: false, canReload: false, busy: false }).reload).toEqual({ disabled: true, icon: "rotate-cw", label: "Reload" });
  });
});
