// A web link the person clicked in Papote: the shell opens `?open=<url>` and gives the same address
// as the context's `clickedLink`. It loads at once in a tab of the person's (the new-tab page shown,
// else a new tab), never in a page they have nor in an agent's. Any other `?open=` waits for Enter.

import { describe, expect, it, vi } from "vitest";
import {
  agentPage, backend, boot, calls, field, lifecycle, list, note, opened, page, person, settled, share, shell, slowCalls, start, tabNodes, turns, type World,
} from "./harness.ts";

lifecycle();

const world = (over: Partial<World> = {}): World => ({ tabs: [person(1), person(2)], active: "t1", ...over });
const url = "https://example.com/";
const clicked = { clickedLink: url };
const refuse = (words: string) => () => { throw new Error(words); };
const waitsForEnter = () => {
  expect(calls("page.tab_new")).toEqual([]);
  expect(opened()).toEqual([]);
  expect(field().props.value).toBe(url);
  expect(note()).toContain("press Enter to open it");
};

describe("a clicked link", () => {
  it("opens a new tab at init, loads the address at once and shows it, leaving the person's page alone", async () => {
    await start(backend(world()), { open: url }, clicked);
    await vi.waitFor(() => { expect(opened()).toEqual([url]); });
    await settled();
    expect(calls("page.tab_new")).toHaveLength(1);
    expect(calls("page.open")).toEqual([{ url, tab: "t100" }]);
    expect(tabNodes()).toHaveLength(3);
    expect(page().props.page).toEqual({ tab: 100 });
    expect(field().props.value).toBe(url);
    expect(note()).not.toContain("press Enter to open it");
    expect(shell.navigations()).toMatchObject([{ t: "navigate", query: {}, replace: true }]);
  });

  it("opens by a later context, leaving an agent's page for a tab of the person's", async () => {
    const agent = agentPage();
    await start(backend(world({ tabs: [person(1), agent] })), { agent: agent.id });
    expect(page().props.page).toEqual({ conversation: agent.id });
    shell.context({ open: url }, clicked);
    await vi.waitFor(() => { expect(calls("page.open")).toEqual([{ url, tab: "t100" }]); });
    await settled();
    expect(page().props.page).toEqual({ tab: 100 });
  });

  it("loads in the active tab while it is still the new-tab page", async () => {
    await start(backend(world({ tabs: [person(1, { url: "about:blank", title: "" })] })), { open: url }, clicked);
    await vi.waitFor(() => { expect(calls("page.open")).toEqual([{ url, tab: "t1" }]); });
    expect(calls("page.tab_new")).toEqual([]);
    expect(field().props.value).toBe(url);
  });

  it.each([
    ["shared with an agent", { shares: [share("read")] }],
    ["loading", { loading: true }],
  ])("opens a new tab when the new-tab page shown is %s", async (_what, over) => {
    await start(backend(world({ tabs: [person(1, { url: "about:blank", title: "", ...over })] })), { open: url }, clicked);
    await vi.waitFor(() => { expect(calls("page.open")).toEqual([{ url, tab: "t100" }]); });
    expect(calls("page.tab_new")).toHaveLength(1);
  });

  it("loads in the first tab made while the person had none, making no second one", async () => {
    await start(backend({ tabs: [], active: null }), { open: url }, clicked);
    await vi.waitFor(() => { expect(calls("page.open")).toEqual([{ url, tab: "t100" }]); });
    await settled();
    expect(calls("page.tab_new")).toHaveLength(1);
    expect(tabNodes()).toHaveLength(1);
  });

  it("still opens when it comes before the tab has read its tabs", async () => {
    const w = world();
    let answer!: () => void;
    const gate = new Promise<void>((resolve) => { answer = resolve; });
    await boot(backend(w, { "page.tabs": async () => { await gate; return list(w); } }));
    shell.context({ open: url }, clicked);
    await vi.waitFor(() => { expect(calls("page.tabs").length).toBeGreaterThan(0); });
    await turns();
    expect(opened()).toEqual([]);
    answer();
    await vi.waitFor(() => { expect(calls("page.open")).toEqual([{ url, tab: "t100" }]); });
    expect(calls("page.tab_new")).toHaveLength(1);
  });

  it("opens once, though the context comes again while it loads, and never again on a poll or a return", async () => {
    const slow = slowCalls();
    await boot(backend(world(), { "page.open": slow.handler }), { open: url }, clicked);
    await vi.waitFor(() => { expect(slow.pending).toHaveLength(1); });
    shell.context({ open: url }, clicked);
    await turns();
    slow.pending[0]?.resolve();
    await settled();
    shell.shown(false);
    shell.shown(true);
    await settled();
    expect(calls("page.tab_new")).toHaveLength(1);
    expect(opened()).toEqual([url]);
  });

  it("opens two tabs for two links clicked quickly", async () => {
    const other = "https://docs.rs/serde";
    await start(backend(world()));
    shell.context({ open: url }, clicked);
    shell.context({ open: other }, { clickedLink: other });
    await vi.waitFor(() => { expect(calls("page.open")).toEqual([{ url, tab: "t100" }, { url: other, tab: "t101" }]); });
    await settled();
    expect(tabNodes()).toHaveLength(4);
    expect(page().props.page).toEqual({ tab: 101 });
  });
});

describe("a clicked link that cannot open", () => {
  it.each([
    ["the limit on tabs", backend(world(), { "page.tab_new": refuse("too many tabs") }), "too many tabs"],
    ["no browser found", backend(world(), { "page.tabs": refuse("no browser found"), "page.tab_new": refuse("no browser found") }), "no browser found"],
    ["a new tab the list does not hold", backend(world(), { "page.tab_new": () => ({ id: "t9" }) }), "The tabs could not be read: page.tab_new: no new tab"],
  ])("shows %s, the address kept in the bar", async (_what, handlers, words) => {
    await start(handlers, { open: url }, clicked);
    await vi.waitFor(() => { expect(note()).toContain(words); });
    expect(opened()).toEqual([]);
    expect(field().props.value).toBe(url);
  });

  it.each([
    ["a failure", "could not open https://example.com/: the browser closed", (text: string) => { expect(note()).toContain(text); }],
    ["a page that does not load", "could not open https://example.com/: net::ERR_NAME_NOT_RESOLVED", () => { expect(shell.text()).not.toContain("press Enter to open it"); }],
  ])("shows %s of the load in its new tab, the address kept in the bar", async (_what, words, check) => {
    await start(backend(world(), { "page.open": refuse(words) }), { open: url }, clicked);
    await vi.waitFor(() => { expect(opened()).toEqual([url]); });
    await settled();
    check(words);
    expect(calls("page.open")).toEqual([{ url, tab: "t100" }]);
    expect(tabNodes().map((t) => t.props.current === true)).toEqual([false, false, true]);
    expect(field().props.value).toBe(url);
  });
});

describe("an address no click of the person's asked for", () => {
  it.each([{}, { clickedLink: "https://example.com/other" }, { clickedLink: 5 }, { clickedLink: null }, { clickedLink: [url] }])(
    "waits in the bar for Enter, with the context %j",
    async (extra) => {
      await start(backend(world()), { open: url }, extra);
      waitsForEnter();
    },
  );

  it("waits for Enter when it comes by a later context with no clickedLink", async () => {
    await start(backend(world()));
    shell.context({ open: url });
    await settled();
    waitsForEnter();
  });

  it.each(["javascript:alert(1)", "file:///etc/passwd", "data:text/html,x", "about:blank"])("is never opened when it is not a web address: %s", async (address) => {
    await start(backend(world()), { open: address }, { clickedLink: address });
    expect(calls("page.tab_new")).toEqual([]);
    expect(opened()).toEqual([]);
    expect(shell.navigations()).toEqual([]);
  });

  it("asks nothing when the click names no `open`", async () => {
    await start(backend(world()), {}, clicked);
    expect(calls("page.tab_new")).toEqual([]);
    expect(opened()).toEqual([]);
  });
});
