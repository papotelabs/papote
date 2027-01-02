// What the Browser tab keeps of itself (views/keptTabs.ts): each page tab's bar (typed text, a
// link's offer), the agent's page shown (in the address), and the person's page tabs, put back in
// an engine that starts with none. Each test sets things as the person would, stops the view (its
// worker is stopped on a tab switch) and starts a new one on the same store.

import { describe, expect, it } from "vitest";
// The harness first: it installs a shell, which keptTabs.ts's `keptState()` needs as it loads.
import { agentPage, backend, calls, field, lifecycle, note, opened, page, person, send, settled, shell, start, strip, tabByLabel, type World } from "./harness.ts";
import { barOfState, readBar, readSession } from "../views/keptTabs.ts";
import { initial } from "../views/model.ts";

lifecycle();

const world = (over: Partial<World> = {}): World => ({ tabs: [person(1), person(2)], active: "t1", ...over });

/** Stops the view as the shell does on a tab switch, once what it keeps is written. */
async function leave(): Promise<Map<string, unknown>> {
  shell.dispose();
  await settled();
  return shell.state;
}

describe("the address bar", () => {
  it("keeps the text typed and not opened, per page tab, through the view's restart", async () => {
    const w = world();
    await start(backend(w));
    shell.event(field(), "input", { value: "docs.rs/ser" });
    const state = await leave();
    expect(state.get("browser.bar")).toEqual([["t1", { text: "docs.rs/ser" }]]);
    await start(backend(w), {}, state);
    expect(field().props.value).toBe("docs.rs/ser");
    expect(opened()).toEqual([]);
    await send(strip(), "select", { key: "t2" });
    expect(field().props.value).toBe("http://localhost:5172/");
    await send(strip(), "select", { key: "t1" });
    expect(field().props.value).toBe("docs.rs/ser");
  });

  it("drops the draft once it is opened", async () => {
    const w = world();
    await start(backend(w), {}, new Map([["browser.bar", [["t1", { text: "docs.rs" }]]]]));
    await send(field(), "submit", { value: "docs.rs" });
    expect(opened()).toEqual(["docs.rs"]);
    expect(shell.state.has("browser.bar")).toBe(false);
  });

  it("never keeps a link's offer (it may come from a secret conversation), and drops what the tab kept before", async () => {
    const url = "https://docs.rs/serde";
    await start(backend(world()), { open: url }, new Map([["browser.bar", [["t1", { text: "typed before" }]]]]));
    expect(field().props.value).toBe(url);
    expect(note()).toContain("press Enter to open it");
    const state = await leave();
    expect(state.has("browser.bar")).toBe(false);
    await start(backend(world()), {}, new Map([["browser.bar", [["t1", { text: url, offer: true }]]]]));
    expect(note().includes("press Enter")).toBe(false);
    expect(opened()).toEqual([]);
  });

  it("keeps a phrase and a plain address, never an address with a user part, a query or a fragment", async () => {
    const kept = async (text: string): Promise<boolean> => {
      await start(backend(world()));
      shell.event(field(), "input", { value: text });
      return (await leave()).has("browser.bar");
    };
    expect(await kept("rust serde docs")).toBe(true);
    expect(await kept("docs.rs/serde")).toBe(true);
    expect(await kept(["me", "example.test/x"].join("@"))).toBe(false);
    expect(await kept("https://example.test/x?key=1")).toBe(false);
    expect(await kept("example.test/x#part")).toBe(false);
    expect(await kept("https://example.test/search?q=two words&k=1")).toBe(false);
    expect(await kept(["me", " example.test/x"].join("@"))).toBe(false);
    expect(await kept("what is serde?")).toBe(false);
    // Typed on into one: what was kept for the tab goes.
    await start(backend(world()), {}, new Map([["browser.bar", [["t1", { text: "example.test/x" }]]]]));
    shell.event(field(), "input", { value: "example.test/x?q" });
    expect((await leave()).has("browser.bar")).toBe(false);
  });

  it("forgets the bar of a tab that closed, and reads only what is shaped as kept", async () => {
    await start(backend(world({ tabs: [person(2)], active: "t2" })), {}, new Map([["browser.bar", [["t1", { text: "gone" }]]]]));
    expect(shell.state.has("browser.bar")).toBe(false);
    expect(readBar({ text: "https://a.test/", offer: true })).toBeUndefined();
    expect(readBar({ text: "a.test/?x=1" })).toBeUndefined();
    expect(readBar({ text: "  " })).toBeUndefined();
    expect(readBar({ text: 5 })).toBeUndefined();
    expect(barOfState({ ...initial(), address: "x", editing: true, opening: "x" })).toBeNull();
  });
});

describe("the agent's page shown", () => {
  const agent = agentPage("c_fixlayout");

  it("is in the address, marked as the view's own, and leaves it for the person's tab", async () => {
    await start(backend(world({ tabs: [person(1), agent] })));
    await send(strip(), "select", { key: agent.id });
    expect(shell.navigations().at(-1)).toMatchObject({ query: { agent: agent.id, kept: "1" }, replace: true });
    await send(strip(), "select", { key: "t1" });
    expect(shell.navigations().at(-1)).toMatchObject({ query: {}, replace: true });
  });

  it("comes back from the address the view kept, with nothing written again", async () => {
    await start(backend(world({ tabs: [person(1), agent] })), { agent: agent.id, kept: "1" });
    expect(page().props.page).toEqual({ conversation: agent.id });
    expect(shell.navigations()).toEqual([]);
  });

  it("is kept the same way once a link's ask is shown, so a return shows it again", async () => {
    await start(backend(world({ tabs: [person(1), agent] })), { agent: agent.id });
    expect(page().props.page).toEqual({ conversation: agent.id });
    expect(shell.navigations()).toMatchObject([{ query: { agent: agent.id, kept: "1" }, replace: true }]);
  });

  it("waits for a good read of the list, then falls back unsaid when the kept page is gone", async () => {
    let fail = true;
    const handlers = backend(world({ tabs: [person(1)] }));
    const read = handlers["page.tabs"] as () => unknown;
    await start({ ...handlers, "page.tabs": () => { if (fail) throw new Error("no core"); return read(); } }, { agent: agent.id, kept: "1" });
    expect(shell.navigations()).toEqual([]);
    fail = false;
    shell.shown(false);
    shell.shown(true);
    await settled();
    expect(note()).toBe("");
    expect(page().props.page).toEqual({ tab: 1 });
    expect(shell.navigations()).toMatchObject([{ query: {}, replace: true }]);
  });
});

describe("the person's page tabs", () => {
  it("keeps their addresses and the one in front, never a share nor an address's query or fragment", async () => {
    const shared = { conversation: "c_fixlayout", level: "control" as const, site: "a.test", duration: "untilStopped" as const };
    await start(backend(world({ tabs: [person(1, { url: "https://a.test/x?code=abc#frag", shares: [shared] }), person(2), person(3, { url: "about:blank" }), agentPage()], active: "t2" })));
    expect(shell.state.get("browser.session")).toEqual({ urls: ["https://a.test/x", "http://localhost:5172/"], front: 1 });
    expect(JSON.stringify([...shell.state])).not.toContain("c_fixlayout");
  });

  it("puts them back in an engine with none: the one in front opened, the others opened once selected", async () => {
    const w: World = { tabs: [], active: null };
    let next = 50;
    const handlers = backend(w, {
      "page.tab_new": (a) => {
        const t = person(next, { url: typeof a.url === "string" ? a.url : "about:blank", title: "" });
        next += 1;
        w.tabs.push(t);
        w.active = t.id;
        return t;
      },
    });
    await start(handlers, {}, new Map([["browser.session", { urls: ["https://a.test/", "https://b.test/"], front: 1 }]]));
    expect(calls("page.tab_new")).toEqual([{}, { url: "https://b.test/" }]);
    expect(calls("page.tab_activate")).toEqual([{ tab: "t51" }]);
    expect(tabByLabel("a.test").props.current).not.toBe(true);
    expect(opened()).toEqual([]);
    await send(strip(), "select", { key: "t50" });
    await settled();
    expect(opened()).toEqual(["https://a.test/"]);
  });

  it("makes one new tab when nothing is kept, and never puts tabs back in an engine that has some", async () => {
    await start(backend({ tabs: [], active: null }));
    expect(calls("page.tab_new")).toEqual([{}]);
    await start(backend(world()), {}, new Map([["browser.session", { urls: ["https://a.test/"], front: 0 }]]));
    expect(calls("page.tab_new")).toEqual([]);
  });

  it("keeps a session of 30 long addresses under the store's limit, the front kept", async () => {
    const long = (n: number) => person(n, { url: `https://site${n}.test/${"p".repeat(900)}` });
    const tabs = Array.from({ length: 30 }, (_, i) => long(i + 1));
    await start(backend(world({ tabs, active: "t15" })));
    const kept = shell.state.get("browser.session") as { urls: string[]; front: number };
    expect(JSON.stringify(kept).length < 16 * 1024).toBe(true);
    expect(kept.urls.length > 1 && kept.urls.length < 30).toBe(true);
    expect(kept.urls[kept.front]?.startsWith("https://site15.test/")).toBe(true);
  });

  it("leaves the kept session as it was when its restore makes no tab", async () => {
    const before = { urls: ["https://a.test/", "https://b.test/"], front: 0 };
    let refuse = true;
    const w: World = { tabs: [], active: null };
    const handlers = backend(w);
    const make = handlers["page.tab_new"] as (a: Record<string, unknown>) => unknown;
    await start({ ...handlers, "page.tab_new": (a) => { if (refuse) throw new Error("too many tabs"); return make(a); } }, {}, new Map([["browser.session", before]]));
    expect(shell.state.get("browser.session")).toEqual(before);
    refuse = false;
    await send(strip(), "add");
    expect(shell.state.get("browser.session")).toEqual(before);
  });

  it("reads a session leniently", () => {
    expect(readSession({ urls: ["https://a.test/", "file:///etc/passwd", "https://b.test/?q=1", 5], front: 9 })).toEqual({ urls: ["https://a.test/"], front: 0 });
    expect(readSession({ urls: [] })).toBeUndefined();
    expect(readSession("x")).toBeUndefined();
  });
});
