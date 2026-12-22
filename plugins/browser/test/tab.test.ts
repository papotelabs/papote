// The Browser tab against a stand-in shell and a fake backend: the address bar, the buttons, the
// agents' pages, a `browser:` link's arrival, and hostile addresses and answers. The page itself is
// the shell's `ui-browser` (a screencast that never starts is a `live` that never arrives).

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";

let shell: FakeShell;
/** Every shell a test started: each tab keeps polling through the global `postMessage` until disposed. */
let started: FakeShell[] = [];

const at = (url: string, over: Record<string, unknown> = {}) => ({ url, title: "", canGoBack: false, canGoForward: false, ...over });

function backend(overrides: Record<string, Handler> = {}): Record<string, Handler> {
  return {
    "page.agents": () => ({ pages: [] }),
    "page.history": () => at("http://localhost:5173/"),
    "page.open": () => ({}),
    "page.navigate": () => at("http://localhost:5173/next"),
    ...overrides,
  };
}

/** Lets the tab and the stand-in shell finish what they were told: the shell's own wait, or, under fake timers (which stop its `setTimeout`), turns of the fake clock. */
async function settled(): Promise<void> {
  if (!vi.isFakeTimers()) return shell.settle();
  for (let i = 0; i < 10; i += 1) await vi.advanceTimersByTimeAsync(1);
}

async function start(handlers: Record<string, Handler> = backend(), query: Record<string, unknown> = {}): Promise<void> {
  shell = new FakeShell(handlers);
  started.push(shell);
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(query);
  await settled();
  expect(shell.refused).toEqual([]);
}

async function send(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await settled();
  expect(shell.refused).toEqual([]);
}

const page = () => shell.one("ui-browser");
const field = () => shell.one("ui-text-field");
const bar = () => shell.one("ui-page-toolbar");
type Item = { key: string; label: string; icon?: string; disabled?: boolean };
/** A toolbar entry by its label now (Reload turns into Stop). */
const button = (label: string): Item => {
  const found = (bar().props.items as Item[]).find((i) => i.label === label);
  if (!found) throw new Error(`the toolbar has no entry ${label}`);
  return found;
};
/** Presses a toolbar entry by its label. */
const press = (label: string) => send(bar(), "press", { key: button(label).key });
const note = () => shell.text(shell.one("ui-text"));
const opened = () => shell.calls.filter((c) => c.handler === "page.open").map((c) => c.args.url);

// The tab polls every second while shown: a timer left from one test would draw into the next.
const realSetInterval = globalThis.setInterval;
let intervals: ReturnType<typeof setInterval>[] = [];

beforeEach(() => {
  vi.useRealTimers();
  globalThis.setInterval = ((fn: () => void, ms?: number) => {
    const timer = realSetInterval(fn, ms);
    intervals.push(timer);
    return timer;
  }) as typeof setInterval;
});

afterEach(async () => {
  // A tab left running keeps polling through the next test's shell, and its answers land on that test's calls: dispose every one.
  vi.useRealTimers();
  for (const each of started) each.dispose();
  await started[0]?.settle();
  started = [];
  for (const timer of intervals) clearInterval(timer);
  intervals = [];
  globalThis.setInterval = realSetInterval;
});

describe("the bar before a page is open", () => {
  it("says no page is open, with every button off", async () => {
    await start();
    expect(note()).toContain("No page is open");
    expect(button("Back").disabled).toBe(true);
    expect(button("Forward").disabled).toBe(true);
    expect(button("Reload").disabled).toBe(true);
    expect(page().props.page).toBe("person");
    // One header: the title, with the picker and the address as its toolbar's controls.
    expect(shell.one("ui-page-header").props.title).toBe("Browser");
    expect(bar().children).toEqual([shell.one("ui-select").id, field().id]);
  });

  it("stays quiet when the screencast never starts: no live event, nothing to read or reload", async () => {
    await start();
    await settled();
    expect(button("Reload").disabled).toBe(true);
    expect(note()).toContain("No page is open");
    expect(shell.calls.filter((c) => c.handler === "page.history")).toEqual([]);
  });
});

describe("the address bar", () => {
  it("opens what is typed, trimmed, and follows the page's address", async () => {
    await start();
    await send(field(), "submit", { value: "  docs.rs  " });
    expect(opened()).toEqual(["docs.rs"]);
    expect(field().props.value).toBe("http://localhost:5173/");
  });

  it("keeps what the person is typing when the page moves", async () => {
    await start();
    await send(field(), "input", { value: "docs.r" });
    await send(page(), "live", { live: true });
    expect(field().props.value).not.toBe("http://localhost:5173/");
  });

  it("opens nothing for an empty address", async () => {
    await start();
    await send(field(), "submit", { value: "   " });
    expect(opened()).toEqual([]);
  });

  it.each(["javascript:alert(1)", "file:///C:/Windows/win.ini", "data:text/html,<script>1</script>", "javascript://%0aalert(1)"])(
    "sends %s to the backend as typed, which refuses it, and shows the refusal",
    async (url) => {
      await start(backend({ "page.open": () => { throw new Error("page.open: only http, https and about:blank addresses open"); } }));
      await send(field(), "submit", { value: url });
      expect(opened()).toEqual([url]);
      expect(note()).toContain("only http, https and about:blank");
      expect(shell.one("ui-text").props.tone).toBe("danger");
    },
  );

  it("shows a failure that is not an Error, and a very long one, as text", async () => {
    await start(backend({ "page.open": () => { throw new Error("x".repeat(50_000)); } }));
    await send(field(), "submit", { value: "a.test" });
    expect(note()).toHaveLength(50_000);
  });
});

describe("the buttons", () => {
  async function live(history = at("http://localhost:5173/", { canGoBack: true, canGoForward: true })): Promise<void> {
    await start(backend({ "page.history": () => history }));
    await send(page(), "live", { live: true });
  }

  it("enable Back and Forward when the page can go there, and send each action", async () => {
    await live();
    expect(button("Back").disabled).toBe(false);
    expect(button("Forward").disabled).toBe(false);
    await press("Back");
    await press("Forward");
    await press("Reload");
    expect(shell.calls.filter((c) => c.handler === "page.navigate").map((c) => c.args.action)).toEqual(["back", "forward", "reload"]);
  });

  it("turns Reload into Stop while a call runs", async () => {
    let release: (v: unknown) => void = () => undefined;
    await start(backend({ "page.history": () => at("http://a.test/"), "page.navigate": () => new Promise((r) => { release = r; }) }));
    await send(page(), "live", { live: true });
    shell.event(bar(), "press", { key: "reload" });
    await vi.waitFor(() => { expect(button("Stop").icon).toBe("x"); });
    expect(button("Stop").icon).toBe("x");
    release(at("http://a.test/b"));
    await settled();
    expect(button("Reload").icon).toBe("rotate-cw");
    expect(field().props.value).toBe("http://a.test/b");
  });

  it("shows a failed navigation's words", async () => {
    await live();
    shell.handlers["page.navigate"] = () => { throw new Error("page closed"); };
    await press("Back");
    expect(note()).toContain("page closed");
  });

  it("turns the buttons off when the page goes away", async () => {
    await live();
    await send(page(), "live", { live: false });
    expect(button("Back").disabled).toBe(true);
  });
});

describe("following the page", () => {
  it("reads the page's history each second while shown, and stops when hidden or disposed", async () => {
    // The shell hands each answer over in a timer turn of its own, and the poll is a timer: both run on the fake clock, so no loaded machine can make one late.
    vi.useFakeTimers();
    let url = "http://a.test/";
    await start(backend({ "page.history": () => at(url) }));
    await send(page(), "live", { live: true });
    const reads = () => shell.calls.filter((c) => c.handler === "page.history").length;
    const before = reads();
    url = "http://a.test/clicked";
    await vi.advanceTimersByTimeAsync(1000);
    await settled();
    await vi.waitFor(() => { expect(reads()).toBeGreaterThan(before); });
    await vi.waitFor(() => { expect(field().props.value).toBe("http://a.test/clicked"); });
    shell.shown(false);
    await settled();
    const hidden = reads();
    await vi.advanceTimersByTimeAsync(5000);
    await settled();
    expect(reads()).toBe(hidden);
    shell.shown(true);
    await vi.waitFor(() => { expect(reads()).toBeGreaterThan(hidden); });
    const shownAgain = reads();
    await vi.advanceTimersByTimeAsync(1000);
    await vi.waitFor(() => { expect(reads()).toBeGreaterThan(shownAgain); });
    shell.dispose();
    await settled();
    const disposed = reads();
    await vi.advanceTimersByTimeAsync(5000);
    await settled();
    expect(reads()).toBe(disposed);
  });

  it("drops a poll's answer that arrives after a newer poll's", async () => {
    const held: ((url: string) => void)[] = [];
    let hold = false;
    await start(backend({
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

  it("ignores a read that fails: the stream says the page closed", async () => {
    await start(backend({ "page.history": () => { throw new Error("closed"); } }));
    await send(page(), "live", { live: true });
    expect(note()).not.toContain("closed");
  });
});

describe("the agents' pages", () => {
  const agent = { conversation: "c_abc123def", url: "https://docs.rs/serde", title: "serde" };

  it("lists them in the picker and watches one read-only", async () => {
    await start(backend({ "page.agents": () => ({ pages: [agent, { conversation: "c_busy", url: "", title: "" }] }) }));
    const options = shell.one("ui-select").props.options as { value: string; label: string }[];
    expect(options.map((o) => o.value)).toEqual(["person", "c_abc123def", "c_busy"]);
    expect(options[2]?.label).toContain("busy");
    await send(shell.one("ui-select"), "change", { value: "c_abc123def" });
    expect(page().props.page).toEqual({ conversation: "c_abc123def" });
    expect(note()).toContain("An agent's page");
    expect(field().props.value).toBe("https://docs.rs/serde");
    expect(field().props.disabled).toBe(true);
    await send(field(), "submit", { value: "evil.test" });
    expect(opened()).toEqual([]);
    await send(bar(), "press", { key: "back" });
    expect(shell.calls.some((c) => c.handler === "page.navigate")).toBe(false);
  });

  it("takes over an agent's page and releases it, and goes back to the person's own on a change", async () => {
    await start(backend({ "page.agents": () => ({ pages: [agent] }) }));
    await send(shell.one("ui-select"), "change", { value: "c_abc123def" });
    await send(page(), "live", { live: true });
    await press("Take over");
    expect(page().props.takeOver).toBe(true);
    await send(page(), "held", { held: true });
    expect(note()).toContain("You hold this page");
    await press("Release");
    expect(page().props.takeOver).toBe(false);
    await send(page(), "held", { held: false });
    await send(shell.one("ui-select"), "change", { value: "person" });
    expect(page().props.page).toBe("person");
    await send(shell.one("ui-select"), "change", { value: "not-listed" });
    expect(page().props.page).toBe("person");
  });

  it("names the failure when the agents cannot be listed, and clears it when they can", async () => {
    let fail = true;
    await start(backend({ "page.agents": () => { if (fail) throw new Error("no pages"); return { pages: [] }; } }));
    expect(note()).toContain("The agents' pages could not be listed: no pages");
    fail = false;
    shell.shown(false);
    await settled();
    shell.shown(true);
    await settled();
    expect(note()).not.toContain("no pages");
  });

  it("keeps Stop while a call runs, when the agents' list fails meanwhile", async () => {
    let release: (v: unknown) => void = () => undefined;
    let failAgents = false;
    await start(backend({
      "page.history": () => at("http://a.test/"),
      "page.navigate": () => new Promise((r) => { release = r; }),
      "page.agents": () => { if (failAgents) throw new Error("no pages"); return { pages: [] }; },
    }));
    await send(page(), "live", { live: true });
    shell.event(bar(), "press", { key: "reload" });
    await vi.waitFor(() => { expect(button("Stop").icon).toBe("x"); });
    failAgents = true;
    shell.shown(false);
    shell.shown(true);
    await vi.waitFor(() => { expect(note()).toContain("could not be listed"); });
    expect(button("Stop").icon).toBe("x");
    release(at("http://a.test/b"));
    await settled();
    expect(button("Reload").icon).toBe("rotate-cw");
  });

  it("keeps Stop while a call runs, when a link names an agent with no page", async () => {
    let release: (v: unknown) => void = () => undefined;
    await start(backend({ "page.history": () => at("http://a.test/"), "page.navigate": () => new Promise((r) => { release = r; }) }));
    await send(page(), "live", { live: true });
    shell.event(bar(), "press", { key: "reload" });
    await vi.waitFor(() => { expect(button("Stop").icon).toBe("x"); });
    shell.context({ agent: "c_gone" });
    await vi.waitFor(() => { expect(note()).toContain("That agent has no open page now."); });
    expect(button("Stop").icon).toBe("x");
    release(at("http://a.test/b"));
    await settled();
  });

  it("falls back to the person's page when the watched agent's page closes", async () => {
    let pages: unknown[] = [agent];
    await start(backend({ "page.agents": () => ({ pages }) }));
    await send(shell.one("ui-select"), "change", { value: "c_abc123def" });
    pages = [];
    shell.shown(false);
    await settled();
    shell.shown(true);
    await settled();
    expect(page().props.page).toBe("person");
  });

  it("says so when the agent a link names has no open page", async () => {
    await start(backend(), { agent: "c_gone" });
    expect(note()).toContain("That agent has no open page now.");
    expect(shell.navigations()).toHaveLength(1);
  });

  it("watches the agent a link names", async () => {
    await start(backend({ "page.agents": () => ({ pages: [agent] }) }), { agent: "c_abc123def" });
    expect(page().props.page).toEqual({ conversation: "c_abc123def" });
  });
});

describe("a browser: link's arrival", () => {
  it("puts the whole address it carries in the bar, clears the query, and opens it only on Enter", async () => {
    const url = "http://localhost:8080/admin/delete?id=7";
    await start(backend(), { open: url });
    expect(opened()).toEqual([]);
    expect(field().props.value).toBe(url);
    expect(note()).toContain("press Enter to open it");
    expect(shell.navigations()).toMatchObject([{ t: "navigate", query: {}, replace: true }]);
    await send(field(), "submit", { value: url });
    expect(opened()).toEqual([url]);
    expect(note()).not.toContain("press Enter to open it");
  });

  it("keeps the asked address in the bar while the page moves", async () => {
    await start(backend(), { open: "https://docs.rs/serde" });
    await send(page(), "live", { live: true });
    expect(field().props.value).toBe("https://docs.rs/serde");
  });

  it.each([{ open: "javascript:alert(1)" }, { open: "file:///etc/passwd" }, { open: "data:text/html,x" }, { open: "https://a b/" }, { agent: "../x" }, { open: 5 }, {}])(
    "asks nothing of the query %j",
    async (query) => {
      await start(backend(), query);
      expect(opened()).toEqual([]);
      expect(shell.navigations()).toEqual([]);
    },
  );

  it("follows a later context", async () => {
    await start();
    shell.context({ open: "http://localhost:3000/" });
    await settled();
    expect(opened()).toEqual([]);
    expect(field().props.value).toBe("http://localhost:3000/");
  });
});
