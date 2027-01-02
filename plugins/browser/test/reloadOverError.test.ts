// Papote's page reloads just after the person's Enter on a tab that already shows the engine's
// error page (http://10.255.255.7/ failed, then Enter on http://10.255.255.8/): that older error
// page is not the new address's failure, so the view that starts shows the address asked for and
// follows its load (openRecord.ts). The record still ends when the load asked for fails, is
// stopped or expires, when the same address was asked again over its own error page, and the
// view never follows a load the page starts itself.

import { describe, expect, it, vi } from "vitest";
import { OPEN_KEY, resumeOf } from "../views/openRecord.ts";
import { backend, field, hasButton, lifecycle, modelTab, person, press, send, settled, shell, start, tabNodes, type WireTab } from "./harness.ts";

lifecycle();

const TIMED_OUT = "net::ERR_CONNECTION_TIMED_OUT";
const badges = () => shell.all("ui-badge").map((b) => shell.text(b));
const kept = () => shell.state.get(OPEN_KEY);
const bar = () => field().props.value;
const poll = () => vi.advanceTimersByTimeAsync(1000);

/** t1 shows the engine's error page of 10.255.255.7; the person opens `address`, and Papote's page reloads at once. Answers t1, as the backend holds it. */
async function openOverErrorThenReload(address: string): Promise<WireTab> {
  vi.useFakeTimers();
  const tab = person(1, { url: "http://10.255.255.7/", title: "10.255.255.7", loadError: TIMED_OUT });
  const w = { tabs: [tab], active: "t1" };
  await start(backend(w));
  await send(field(), "submit", { value: address });
  await poll(); // the poll reads the list again, still at the old error page
  expect(kept()).toMatchObject({ tab: "t1", url: openedOf(address) });
  const state = shell.state;
  shell.dispose();
  await settled();
  await start(backend(w), {}, state);
  return tab;
}

const openedOf = (address: string) => (address.startsWith("http") ? address : `http://${address}/`);

describe("a reload just after an open over an error page", () => {
  it("shows the address asked for with Stop, not the old address, then follows its load to its end", async () => {
    const t1 = await openOverErrorThenReload("http://10.255.255.8/");
    expect(bar()).toBe("http://10.255.255.8/");
    expect(hasButton("Stop")).toBe(true);
    expect(badges()).toEqual([]);
    expect(tabNodes().map((t) => t.props.label)).toEqual(["10.255.255.8"]);
    await poll();
    expect(bar()).toBe("http://10.255.255.8/");
    Object.assign(t1, { loading: true, loadingUrl: "http://10.255.255.8/" });
    await poll();
    expect(bar()).toBe("http://10.255.255.8/");
    expect(kept()).toBeDefined();
    // It fails in turn: the new error page ends the record, and the bar keeps the address asked for.
    Object.assign(t1, { loading: false, loadingUrl: undefined, url: "http://10.255.255.8/" });
    await poll();
    expect(bar()).toBe("http://10.255.255.8/");
    expect(hasButton("Reload")).toBe(true);
    expect(kept()).toBeUndefined();
  });

  it("ends when the address asked for fails before a list saw it load", async () => {
    const t1 = await openOverErrorThenReload("http://10.255.255.8/");
    t1.url = "http://10.255.255.8/";
    await poll();
    expect(bar()).toBe("http://10.255.255.8/");
    expect(hasButton("Reload")).toBe(true);
    expect(kept()).toBeUndefined();
  });

  it("ends when the failure is another code on the same page", async () => {
    const t1 = await openOverErrorThenReload("http://10.255.255.8/");
    t1.loadError = "net::ERR_ADDRESS_UNREACHABLE";
    await poll();
    expect(kept()).toBeUndefined();
  });

  it("ends at once when the same address was asked again over its own error page", async () => {
    vi.useFakeTimers();
    const tab = person(1, { url: "http://10.255.255.7/", loadError: TIMED_OUT });
    const w = { tabs: [tab], active: "t1" };
    await start(backend(w));
    await send(field(), "submit", { value: "http://10.255.255.7/" });
    expect(kept()).toBeUndefined();
  });

  it("spoof: never follows a load the page starts itself, and gives the bar back to the error page's address", async () => {
    const t1 = await openOverErrorThenReload("http://10.255.255.8/");
    Object.assign(t1, { loading: true, loadingUrl: "https://bank.example/" });
    await poll();
    expect(bar()).toBe("http://10.255.255.7/");
    expect(kept()).toBeUndefined();
  });

  it("gives the bar back when the load has not begun within a few seconds, or on Stop", async () => {
    await openOverErrorThenReload("http://10.255.255.8/");
    await vi.advanceTimersByTimeAsync(5000);
    expect(bar()).toBe("http://10.255.255.7/");
    expect(kept()).toBeUndefined();
    shell.dispose();
    await settled();
    await openOverErrorThenReload("http://10.255.255.8/");
    await press("Stop");
    expect(bar()).toBe("http://10.255.255.7/");
    expect(kept()).toBeUndefined();
  });
});

describe("resumeOf over an error page", () => {
  const r = { tab: "t1", url: "http://10.255.255.8/", at: 0 };
  const failed = modelTab({ url: "http://10.255.255.7/", loadError: TIMED_OUT });
  const over = `${TIMED_OUT} http://10.255.255.7/`;

  it("waits while the tab shows the error page it had, and follows the load asked for over it", () => {
    expect(resumeOf(r, failed, failed.url, 10, over)).toBe("wait");
    expect(resumeOf(r, { ...failed, loading: true, loadingUrl: "http://10.255.255.8/" }, failed.url, 10, over)).toBe("follow");
  });

  it("lets go of another error page, one of no error before, or the address asked failing", () => {
    expect(resumeOf(r, failed, failed.url, 10)).toBe("drop");
    expect(resumeOf(r, { ...failed, loadError: "net::ERR_FAILED" }, failed.url, 10, over)).toBe("drop");
    expect(resumeOf(r, { ...failed, url: "http://10.255.255.8/" }, failed.url, 10, over)).toBe("drop");
    expect(resumeOf({ ...r, url: failed.url }, failed, failed.url, 10, over)).toBe("drop");
  });
});
