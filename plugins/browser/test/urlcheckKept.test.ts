// QA f_01MB9SSWYY82Q3FFTEKTH05CYY: the URL check panel mounted again (the person left the Dashboard
// and came back) shows its address's last result, with when it was checked, while it checks again;
// never a result of another address, nor an older success over the last failure
// (views/panel/lastChecks.ts, kept in the views' store).

import { describe, expect, it, vi } from "vitest";
import { KEPT_KEY, KEPT_MAX, keptFor, keptWith, type Kept } from "../views/panel/lastChecks.ts";
import { VIEW_STATE_VALUE_MAX_BYTES } from "@papote/plugin/view";
import { turns } from "./fakeShell.ts";
import { URL, act, answer, button, kv, open, panelLifecycle, refusal, shell } from "./panelHarness.ts";

panelLifecycle();

/** A check held until `release`: the panel mounted again is seen while it checks. */
function heldCheck() {
  let release: (v: unknown) => void = () => {};
  const handler = () => new Promise((r) => { release = r; });
  return { handler, release: (v: unknown) => { release(v); } };
}
const spinner = () => shell.all("ui-spinner");
const checked = (over: Record<string, unknown> = {}) => ({ url: URL, status: 200, elapsedMs: 412, title: "Home", problems: { consoleErrors: 0, exceptions: 0, failedRequests: 0, blockedRequests: 0 }, thumbnail: null, ...over });

describe("the URL check panel mounted again", () => {
  it("shows its address's last result, with when it was checked, while it checks again", async () => {
    const state = new Map<string, unknown>();
    await open({ "url.check": () => answer() }, { url: URL }, { state });
    await vi.waitFor(() => { expect(keptFor(state.get(KEPT_KEY), URL)).not.toBeNull(); });
    const at = keptFor(state.get(KEPT_KEY), URL)?.at;
    shell.dispose();
    const held = heldCheck();
    await open({ "url.check": held.handler }, { url: URL }, { state, held: true });
    await vi.waitFor(() => { expect(shell.one("ui-status").props.state).toBe("succeeded"); });
    expect(shell.one("ui-time").props.at).toBe(at);
    expect(Object.keys(kv())).toContain("Last checked");
    expect(spinner()).toEqual([]);
    // It says it checks again: Check now is busy.
    expect(button("Checking…").props.disabled).toBe(true);
    // The thumbnail comes with the new check, not from the store.
    expect(shell.all("ui-image")).toEqual([]);
    held.release(answer({ status: 503 }));
    await vi.waitFor(() => { expect(shell.one("ui-status").props.state).toBe("failed"); });
    expect(keptFor(state.get(KEPT_KEY), URL)?.checked?.status).toBe(503);
  });

  it("never shows a result of another address", async () => {
    const state = new Map<string, unknown>([[KEPT_KEY, keptWith(undefined, { url: "http://localhost:9999/", at: Date.now() - 60_000, checked: checked(), failure: null })]]);
    await open({ "url.check": heldCheck().handler }, { url: URL }, { state, held: true });
    await vi.waitFor(() => { expect(shell.sent("state-get").length).toBeGreaterThan(0); });
    await turns(); // the store's answer arrives
    expect(shell.all("ui-status")).toEqual([]);
    expect(spinner()).toHaveLength(1);
  });

  it("shows the last failure, not an older success", async () => {
    const state = new Map<string, unknown>();
    let next: () => unknown = () => answer();
    await open({ "url.check": () => next() }, { url: URL }, { state });
    next = () => { throw refusal("timeout", "browser.check: the page did not load within 10 s"); };
    await act(button("Check now"));
    await vi.waitFor(() => { expect(keptFor(state.get(KEPT_KEY), URL)?.failure?.kind).toBe("timeout"); });
    shell.dispose();
    await open({ "url.check": heldCheck().handler }, { url: URL }, { state, held: true });
    await vi.waitFor(() => { expect(shell.one("ui-status").props.state).toBe("failed"); });
    expect(shell.text()).not.toContain("Up");
    expect(shell.all("ui-callout")).toHaveLength(1);
  });

  it("never draws the kept result over the new check's, whichever answers first", async () => {
    const state = new Map<string, unknown>([[KEPT_KEY, keptWith(undefined, { url: URL, at: Date.now() - 60_000, checked: checked({ status: 500 }), failure: null })]]);
    await open({ "url.check": () => answer() }, { url: URL }, { state });
    await turns();
    expect(shell.one("ui-status").props.state).toBe("succeeded");
  });
});

describe("a store that cannot be read or written", () => {
  it("leaves the panel checking as if nothing was kept, with no error shown", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    await open({ "url.check": () => answer() }, { url: URL }, { storeFails: true });
    // The last result not read, not kept (keptState logs its own failed read of the panel's form and fold apart).
    const mine = () => warn.mock.calls.filter((c) => String(c[0]).startsWith("browser:"));
    await vi.waitFor(() => { expect(mine()).toHaveLength(2); });
    expect(shell.one("ui-status").props.state).toBe("succeeded");
    expect(shell.all("ui-callout")).toEqual([]);
    warn.mockRestore();
  });
});

describe("what the store keeps", () => {
  const entry = (n: number, over: Partial<Kept> = {}): Kept => ({ url: `http://localhost:${5000 + n}/`, at: 1_000 + n, checked: checked({ url: `http://localhost:${5000 + n}/` }), failure: null, ...over });

  it("keeps the newest first, one per address, at most a few", () => {
    let value: unknown;
    for (let n = 0; n < KEPT_MAX + 3; n += 1) value = keptWith(value, entry(n));
    value = keptWith(value, entry(KEPT_MAX + 1, { at: 99_999 }));
    const kept = (value as { entries: Kept[] }).entries;
    expect(kept).toHaveLength(KEPT_MAX);
    expect(kept[0]?.at).toBe(99_999);
    expect(new Set(kept.map((k) => k.url)).size).toBe(KEPT_MAX);
    expect(keptFor(value, entry(0).url)).toBeNull();
  });

  it("fits the store's limit, the page's words cut", () => {
    let value: unknown;
    const long = "é".repeat(20_000);
    for (let n = 0; n < KEPT_MAX; n += 1) value = keptWith(value, entry(n, { checked: checked({ title: long }), failure: null }));
    value = keptWith(value, entry(99, { checked: null, failure: { kind: "failed", message: long } }));
    expect(new TextEncoder().encode(JSON.stringify(value)).length).toBeLessThanOrEqual(VIEW_STATE_VALUE_MAX_BYTES);
    expect(keptFor(value, entry(99).url)?.failure?.kind).toBe("failed");
  });

  it("reads nothing from what is not a kept check, a future time, or another shape", () => {
    const good = entry(1);
    for (const bad of [undefined, null, 3, "x", { entries: "x" }, { entries: [{ ...good, at: Date.now() + 3_600_000 }] }, { entries: [{ ...good, checked: { url: 1 } }] },
      { entries: [{ ...good, checked: null, failure: { kind: "busy", message: "" } }] }, { entries: [{ ...good, checked: null, failure: null }] }]) {
      expect(keptFor(bad, good.url)).toBeNull();
    }
    expect(keptFor({ entries: [good] }, good.url)).toMatchObject({ url: good.url, at: good.at });
  });
});
