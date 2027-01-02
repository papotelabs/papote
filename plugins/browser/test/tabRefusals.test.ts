// The Browser tab when the backend says no or answers late: a refused new tab, duplicate or close,
// a history read that fails then works, a locale change, and opens that race the tabs.

import { describe, expect, it, vi } from "vitest";
import {
  agentPage, at, backend, button, calls, field, hasButton, lifecycle, note, noteNode, opened, page, person, press, send, settled, shell, slowCalls, start, strip, submitSlow, tabByLabel, tabNodes, turns, type World,
} from "./harness.ts";

lifecycle();

const world = (over: Partial<World> = {}): World => ({ tabs: [person(1), person(2)], active: "t1", ...over });
const labels = () => tabNodes().map((t) => t.props.label);
const refuse = (words: string) => () => { throw new Error(words); };

describe("a refused tab action", () => {
  it.each([
    ["page.tab_new", "too many tabs", () => send(strip(), "add")],
    ["page.tab_duplicate", "the page cannot be copied", () => press("Duplicate")],
    ["page.tab_close", "the tab is in use", () => send(strip(), "close", { key: "t2" })],
  ] as const)("%s shows its words in the note and keeps the tabs", async (handler, words, act) => {
    await start(backend(world(), { [handler]: refuse(words) }));
    await act();
    expect(calls(handler)).toHaveLength(1);
    expect(note()).toContain(words);
    expect(noteNode().props.tone).toBe("danger");
    expect(labels()).toEqual(["Page 1", "Page 2"]);
    expect(tabByLabel("Page 1").props.current).toBe(true);
    expect(page().props.page).toEqual({ tab: 1 });
  });

  it("clears the refusal with Dismiss: a Retry would not try the action again", async () => {
    await start(backend(world(), { "page.tab_new": refuse("too many tabs") }));
    await send(strip(), "add");
    expect(shell.all("ui-button").map((b) => shell.text(b))).toEqual(["Dismiss"]);
    await send(shell.byText("ui-button", "Dismiss"), "press");
    expect(note()).toBe("");
    expect(calls("page.tab_new")).toHaveLength(1);
  });
});

describe("text typed in the bar that is no address", () => {
  it("says so with Dismiss, never a Retry that could not help", async () => {
    await start(backend(world()));
    await send(field(), "input", { value: "hello world" });
    await send(field(), "submit", { value: "hello world" });
    expect(note()).toContain("“hello world” is not an address");
    expect(shell.all("ui-button").map((b) => shell.text(b))).toEqual(["Dismiss"]);
    expect(calls("page.open")).toEqual([]);
    await send(shell.byText("ui-button", "Dismiss"), "press");
    expect(note()).toBe("");
    expect(calls("page.open")).toEqual([]);
  });
});

describe("a history read", () => {
  it("that fails raises nothing, and the next one moves the bar", async () => {
    let fail = true;
    await start(backend(world(), { "page.history": () => { if (fail) throw new Error("page closed"); return at("http://localhost:5171/moved", { canGoBack: true }); } }));
    await send(page(), "live", { live: true });
    expect(note()).toBe("");
    expect(field().props.value).toBe("http://localhost:5171/");
    expect(button("Back").disabled).toBe(true);
    fail = false;
    await send(page(), "live", { live: true });
    expect(field().props.value).toBe("http://localhost:5171/moved");
    expect(button("Back").disabled).toBe(false);
  });
});

describe("a locale change", () => {
  it("keeps every label, the tabs and the site mark", async () => {
    await start(backend(world({ tabs: [person(1), person(2, { url: "https://docs.rs/" })] })));
    shell.post({ t: "init", api: 1, slot: "shell.tab", context: { tab: "browser", path: [], query: {} }, theme: { mode: "light", tokens: {} }, locale: "de", size: "wide" });
    await settled();
    expect(shell.refused).toEqual([]);
    expect(strip().props).toMatchObject({ label: "Browser tabs", addLabel: "New tab" });
    expect(labels()).toEqual(["Page 1", "Page 2"]);
    expect(field().props).toMatchObject({ label: "Address", placeholder: "Type an address: localhost:5173, docs.rs…" });
    expect(["Back", "Forward", "Reload", "More actions"].every(hasButton)).toBe(true);
    expect(shell.text(shell.one("ui-badge"))).toBe("Local");
    await send(strip(), "select", { key: "t2" });
    expect(shell.text(shell.one("ui-badge"))).toBe("Secure");
  });
});

describe("an open that races the tabs", () => {
  it("whose tab is closed meanwhile ends quietly on the tab shown then", async () => {
    const slow = slowCalls();
    await start(backend(world(), { "page.open": slow.handler }));
    await submitSlow("http://slow.test/");
    shell.event(strip(), "close", { key: "t1" });
    await vi.waitFor(() => { expect(labels()).toEqual(["Page 2"]); });
    expect(page().props.page).toEqual({ tab: 2 });
    slow.pending[0]?.resolve();
    await vi.waitFor(() => { expect(hasButton("Reload")).toBe(true); });
    await settled();
    expect(calls("page.open")).toEqual([{ url: "http://slow.test/", tab: "t1" }]);
    expect(note()).toBe("");
    expect(field().props.value).toBe("http://localhost:5172/");
    expect(shell.all("ui-empty")).toEqual([]);
  });

  it.each([
    ["another of the person's tabs", "t2", { tab: 2 }],
    ["an agent's tab", "c_abc123def", { conversation: "c_abc123def" }],
  ] as const)("that fails late never draws its error over %s shown meanwhile", async (_what, key, ref) => {
    const slow = slowCalls();
    await start(backend(world({ tabs: [person(1), person(2), agentPage()] }), { "page.open": slow.handler }));
    await submitSlow("https://slow.test/");
    shell.event(strip(), "select", { key });
    await vi.waitFor(() => { expect(page().props.page).toEqual(ref); });
    slow.pending[0]?.reject(new Error("browser.open: could not open https://slow.test/: net::ERR_NAME_NOT_RESOLVED"));
    await settled();
    expect(page().props.page).toEqual(ref);
    expect(shell.all("ui-empty")).toEqual([]);
    expect(note()).toBe("");
    // Back on the tab it started on, its failure is there.
    await send(strip(), "select", { key: "t1" });
    expect(shell.one("ui-empty").props.title).toBe("This page did not load");
  });

  it("that fails late still draws its error on the tab it started on, shown again", async () => {
    const slow = slowCalls();
    await start(backend(world({ tabs: [person(1), person(2)] }), { "page.open": slow.handler }));
    await submitSlow("https://slow.test/");
    shell.event(strip(), "select", { key: "t2" });
    await vi.waitFor(() => { expect(page().props.page).toEqual({ tab: 2 }); });
    shell.event(strip(), "select", { key: "t1" });
    await vi.waitFor(() => { expect(page().props.page).toEqual({ tab: 1 }); });
    slow.pending[0]?.reject(new Error("browser.open: could not open https://slow.test/: net::ERR_NAME_NOT_RESOLVED"));
    await settled();
    expect(shell.one("ui-empty").props.title).toBe("This page did not load");
  });

  it("two quick opens both reach the backend in order, and the tab ends idle on the newer", async () => {
    const slow = slowCalls();
    const w = world();
    await start(backend(w, { "page.open": slow.handler, "page.history": () => at("http://two.test/") }));
    shell.event(field(), "submit", { value: "http://one.test/" });
    shell.event(field(), "submit", { value: "http://two.test/" });
    await vi.waitFor(() => { expect(slow.pending).toHaveLength(2); });
    expect(opened()).toEqual(["http://one.test/", "http://two.test/"]);
    // The tab list says where the tab went, as the history does.
    const [first] = w.tabs;
    if (first) first.url = "http://two.test/";
    slow.pending[1]?.resolve();
    await turns();
    slow.pending[0]?.resolve();
    await settled();
    expect(hasButton("Stop")).toBe(false);
    expect(note()).toBe("");
    expect(field().props.value).toBe("http://two.test/");
  });
});
