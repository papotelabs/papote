// The Browser tab never stays stuck loading: an address refused in the view, a refusal from the
// backend, Stop while a slow open runs, and a newer open over an older one.

import { afterEach, describe, expect, it, vi } from "vitest";
import { backend, button, calls, field, lifecycle, note, noteNode, opened, person, send, shell, start, type World } from "./harness.ts";

lifecycle();

const world = (over: Partial<World> = {}): World => ({ tabs: [person(1), person(2)], active: "t1", ...over });
const hasButton = (label: string): boolean => { try { button(label); return true; } catch { return false; } };
const typed = async (value: string) => { await send(field(), "input", { value }); await send(field(), "submit", { value }); };
/** How many times the view wrote the bar's text: a bar that keeps what was typed is not written. */
const barWrites = () => shell.records.filter((r) => r.op === "prop" && r.id === field().id && r.name === "value").length;
/** Turns of the timer queue: `settle` would wait for the open that is held on purpose. */
const turns = async () => { for (let i = 0; i < 10; i += 1) await new Promise((r) => setTimeout(r, 0)); };

/** `page.open` handlers that answer when the test says so; all are released after each test. */
let held: (() => void)[] = [];
afterEach(() => { for (const release of held) release(); held = []; });
function slowOpens() {
  const pending: { resolve: () => void; reject: (e: Error) => void }[] = [];
  const handler = () => new Promise<unknown>((resolve, reject) => {
    pending.push({ resolve: () => resolve({}), reject });
    held.push(() => resolve({}));
  });
  return { pending, handler };
}

const submitSlow = async (value: string) => {
  shell.event(field(), "submit", { value });
  await vi.waitFor(() => { expect(hasButton("Stop")).toBe(true); });
};
const pressStop = async () => {
  shell.event(shell.one("ui-icon-button", { label: "Stop" }), "press");
  await vi.waitFor(() => { expect(hasButton("Reload")).toBe(true); });
};

describe("an address refused in the view", () => {
  it.each([
    ["hello world", "“hello world” is not an address: type an address such as example.com."],
    ["file:///etc/passwd", "This kind of address does not open in the Browser tab: only http and https addresses do."],
  ])("%s: shows the message, makes no call, shows Reload and keeps the text", async (text, message) => {
    await start(backend(world()));
    await send(field(), "input", { value: text });
    const writes = barWrites();
    await send(field(), "submit", { value: text });
    expect(opened()).toEqual([]);
    expect(note()).toContain(message);
    expect(noteNode().props.tone).toBe("danger");
    expect(hasButton("Reload")).toBe(true);
    expect(hasButton("Stop")).toBe(false);
    expect(barWrites()).toBe(writes);
  });

  it.each(["hello world", "file:///etc/passwd"])("%s: is refused too over an engine error page", async (text) => {
    const down = person(1, { url: "chrome-error://chromewebdata/", title: "", loadError: "net::ERR_CONNECTION_REFUSED" });
    await start(backend(world({ tabs: [down, person(2)] })));
    expect(shell.one("ui-empty").props.title).toBe("This page did not load");
    await send(field(), "input", { value: text });
    const writes = barWrites();
    await send(field(), "submit", { value: text });
    expect(opened()).toEqual([]);
    expect(note()).not.toBe("");
    expect(noteNode().props.tone).toBe("danger");
    expect(hasButton("Reload")).toBe(true);
    expect(hasButton("Stop")).toBe(false);
    expect(barWrites()).toBe(writes);
  });
});

describe("a refusal from the backend", () => {
  it("ends the busy state and shows a message with no engine code in the note", async () => {
    await start(backend(world(), { "page.open": () => { throw new Error("browser.open: 192.168.0.1 is a private network address: not opened"); } }));
    await typed("192.168.0.1");
    expect(opened()).toEqual(["192.168.0.1"]);
    expect(note()).toContain("192.168.0.1 is a private network address");
    expect(hasButton("Reload")).toBe(true);
    expect(hasButton("Stop")).toBe(false);
  });

  it("shows the page did not load page for the address on an engine timeout", async () => {
    await start(backend(world(), { "page.open": (a) => { throw new Error(`could not open ${String(a.url)}: net::ERR_CONNECTION_TIMED_OUT`); } }));
    await typed("http://slow.test/");
    const drawn = shell.one("ui-empty");
    expect(drawn.props.title).toBe("This page did not load");
    expect(shell.text(drawn)).toContain("net::ERR_CONNECTION_TIMED_OUT");
    expect(hasButton("Stop")).toBe(false);
  });
});

describe("Stop while a slow open runs", () => {
  it("shows Stop while it runs, then Stop ends the loading state at once and asks the engine to stop", async () => {
    const slow = slowOpens();
    await start(backend(world(), { "page.open": slow.handler }));
    await submitSlow("http://slow.test/");
    expect(calls("page.navigate")).toEqual([]);
    await pressStop();
    expect(hasButton("Stop")).toBe(false);
    await vi.waitFor(() => { expect(calls("page.navigate")).toEqual([{ action: "stop", tab: "t1" }]); });
  });

  it.each(["resolves", "rejects"] as const)("the open that later %s changes nothing back", async (how) => {
    const slow = slowOpens();
    await start(backend(world(), { "page.open": slow.handler }));
    await submitSlow("http://slow.test/");
    await pressStop();
    await vi.waitFor(() => { expect(calls("page.navigate")).toHaveLength(1); });
    await turns();
    const before = shell.text();
    if (how === "resolves") slow.pending[0]?.resolve();
    else slow.pending[0]?.reject(new Error("could not open http://slow.test/: net::ERR_ABORTED"));
    await turns();
    expect(shell.text()).toBe(before);
    expect(hasButton("Reload")).toBe(true);
    expect(hasButton("Stop")).toBe(false);
    expect(note()).toBe("");
    expect(shell.all("ui-empty")).toEqual([]);
  });

  it("leaves no error when the stop call itself fails", async () => {
    const slow = slowOpens();
    await start(backend(world(), {
      "page.open": slow.handler,
      "page.navigate": () => { throw new Error("page.navigate: engine busy"); },
    }));
    await submitSlow("http://slow.test/");
    await pressStop();
    await vi.waitFor(() => { expect(calls("page.navigate")).toEqual([{ action: "stop", tab: "t1" }]); });
    await turns();
    expect(note()).toBe("");
    expect(hasButton("Reload")).toBe(true);
    expect(hasButton("Stop")).toBe(false);
  });
});

describe("a newer open over an older slow one", () => {
  it("drops the older's late rejection: no error, and the newer stays busy", async () => {
    const slow = slowOpens();
    await start(backend(world(), { "page.open": slow.handler }));
    await submitSlow("http://one.test/");
    shell.event(field(), "submit", { value: "http://two.test/" });
    await vi.waitFor(() => { expect(slow.pending).toHaveLength(2); });
    slow.pending[0]?.reject(new Error("could not open http://one.test/: net::ERR_ABORTED"));
    await turns();
    expect(note()).toBe("");
    expect(shell.all("ui-empty")).toEqual([]);
    expect(hasButton("Stop")).toBe(true);
    slow.pending[1]?.resolve();
    await vi.waitFor(() => { expect(hasButton("Reload")).toBe(true); });
    expect(note()).toBe("");
  });
});
