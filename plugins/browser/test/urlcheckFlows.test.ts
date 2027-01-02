// The URL check panel (views/panel/urlcheck.ts) when checks race or fail: an address changed while
// a check runs, a failure then a good check, Check now while one runs, and what the settings form
// refuses or bounds.

import { describe, expect, it, vi } from "vitest";
import { turns, type Handler } from "./fakeShell.ts";
import { URL, act, answer, button, checks, kv, open, panelLifecycle, refusal, settled, shell } from "./panelHarness.ts";

panelLifecycle();

const NEW = "http://localhost:3000/";

/** A `url.check` that answers each call when the test says so; those left are answered after each test. */
function heldChecks() {
  const pending: { url: unknown; resolve: (v: unknown) => void }[] = [];
  const handler: Handler = (args) => new Promise((resolve) => { pending.push({ url: args.url, resolve }); });
  return { pending, handler, releaseAll: () => { for (const p of pending) p.resolve(answer({ url: p.url })); } };
}

/** Opens the settings form and types `url`, then saves. */
async function saveTyped(url: string, minutes?: unknown): Promise<void> {
  await act(button("Panel settings"));
  await act(shell.one("ui-text-field"), "input", { value: url, seq: 1 });
  if (minutes !== undefined) await act(shell.one("ui-number-field"), "change", { value: minutes });
  await act(shell.byText("ui-button", "Save"));
}

describe("a check that races the settings", () => {
  it("drops the old address's answer when the address changed meanwhile, and shows the new one's", async () => {
    const held = heldChecks();
    await open({ "url.check": held.handler }, { url: URL }, { held: true });
    await vi.waitFor(() => { expect(held.pending).toHaveLength(1); });
    shell.config({ url: NEW, minutes: 5 });
    await vi.waitFor(() => { expect(shell.text()).toContain(NEW); });
    held.pending[0]?.resolve(answer({ title: "Old page" }));
    await vi.waitFor(() => { expect(held.pending).toHaveLength(2); });
    expect(checks()).toEqual([URL, NEW]);
    expect(shell.all("ui-kv-item")).toEqual([]);
    expect(shell.text()).not.toContain("Old page");
    held.pending[1]?.resolve(answer({ url: NEW, title: "New page" }));
    await vi.waitFor(() => { expect(kv()["Page title"]).toBe("New page"); });
    held.releaseAll();
  });

  it("drops the old address's failure too", async () => {
    let fail = true;
    const held: ((e: Error) => void)[] = [];
    await open({ "url.check": (a) => (a.url === URL && fail ? new Promise((_, reject) => { held.push(reject); }) : answer({ url: a.url })) }, { url: URL }, { held: true });
    await vi.waitFor(() => { expect(held).toHaveLength(1); });
    fail = false;
    shell.config({ url: NEW, minutes: 5 });
    await vi.waitFor(() => { expect(shell.text()).toContain(NEW); });
    held[0]?.(refusal("failed", "browser.check: could not open http://localhost:5173/: net::ERR_CONNECTION_REFUSED"));
    await vi.waitFor(() => { expect(checks()).toEqual([URL, NEW]); });
    await settled();
    expect(shell.all("ui-callout")).toEqual([]);
    expect(shell.one("ui-status").props.state).toBe("succeeded");
  });
});

describe("a failed check, then a good one", () => {
  it("goes from Down with its message back to Up with the facts, the message gone", async () => {
    let fail = true;
    await open({ "url.check": () => { if (fail) throw refusal("timeout", "browser.check: did not answer within 10000 ms"); return answer(); } }, { url: URL });
    expect(shell.one("ui-status").props.state).toBe("failed");
    expect(shell.all("ui-callout")).toHaveLength(1);
    expect(shell.all("ui-kv-item")).toEqual([]);
    fail = false;
    await act(button("Check now"));
    expect(shell.one("ui-status").props.state).toBe("succeeded");
    expect(shell.all("ui-callout")).toEqual([]);
    expect(kv()["Status code"]).toBe("200");
  });

  it("says a first answer it cannot read is one, with no facts", async () => {
    await open({ "url.check": () => ({ url: URL, status: "200" }) }, { url: URL });
    expect(shell.one("ui-status").props.state).toBe("failed");
    expect(shell.textOf(shell.one("ui-callout"))).toBe("The check's answer could not be read.");
    expect(shell.all("ui-kv")).toEqual([]);
  });
});

describe("Check now while a check runs", () => {
  it("is turned off and labelled Checking…, and starts no second check", async () => {
    const held = heldChecks();
    await open({ "url.check": held.handler }, { url: URL }, { held: true });
    await vi.waitFor(() => { expect(held.pending).toHaveLength(1); });
    held.pending[0]?.resolve(answer());
    await vi.waitFor(() => { expect(shell.all("ui-status")).toHaveLength(1); });
    shell.event(button("Check now"), "press");
    await vi.waitFor(() => { expect(button("Checking…").props.disabled).toBe(true); });
    shell.event(button("Checking…"), "press");
    await turns();
    expect(checks()).toEqual([URL, URL]);
    held.pending[1]?.resolve(answer({ title: "Again" }));
    await vi.waitFor(() => { expect(button("Check now").props.disabled).toBe(false); });
    expect(kv()["Page title"]).toBe("Again");
    held.releaseAll();
  });
});

describe("the settings form", () => {
  it.each([
    ["ftp://x.test"], ["javascript:alert(1)"], ["http://user:pw@a.test/"], ["https://user@a.test/"], ["a b.test"], ["http://"],
    ["a.test/\u0001x"], ["a.test/\u007fx"], [`https://a.test/${"a".repeat(2048)}`], ["data:text/html,x"], ["file:///etc/passwd"],
  ])("refuses %j with why, saves nothing and stays open", async (typed) => {
    await open({ "url.check": () => answer() }, { url: URL });
    await saveTyped(typed);
    expect(shell.one("ui-text-field").props.error).toBe("Type an http or https address, without a user or password.");
    expect(shell.configs).toEqual([]);
    expect(checks()).toEqual([URL]);
  });

  it.each([
    [0, 1], [-5, 1], [1, 1], [1440, 1440], [1441, 1440], [100_000, 1440], [2.4, 2], [2.6, 3], [Number.NaN, 5], ["30", 5], [null, 5],
  ] as const)("saves an interval of %j as %i minutes", async (typed, saved) => {
    await open({ "url.check": () => answer() }, { url: URL });
    await saveTyped(URL, typed);
    expect(shell.configs).toEqual([{ url: URL, minutes: saved }]);
  });

  it("offers the bounds to the number field", async () => {
    await open({ "url.check": () => answer() }, { url: URL });
    await act(button("Panel settings"));
    expect(shell.one("ui-number-field").props).toMatchObject({ min: 1, max: 1440, step: 1 });
    expect(shell.one("ui-text-field").props.maxLength).toBe(2048);
  });
});
