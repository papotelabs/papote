// Papote's page reloads just after the person's Enter, before the engine began the load: the view
// that starts shows the address the person asked for, from the record the view before kept
// (openRecord.ts), and follows that load alone, never one the page starts itself; a record too old,
// of a tab gone, or of a load that never begins shows nothing.

import { describe, expect, it, vi } from "vitest";
import { OPEN_KEY } from "../views/openRecord.ts";
import { backend, field, hasButton, lifecycle, person, press, send, settled, shell, start, type WireTab, type World } from "./harness.ts";

lifecycle();

const badges = () => shell.all("ui-badge").map((b) => shell.text(b));
const kept = () => shell.state.get(OPEN_KEY);
const bar = () => field().props.value;
/** The tab list read again, as the poll does every second. */
const poll = () => vi.advanceTimersByTimeAsync(1000);
const onOld = (tab = person(1, { url: "https://old.test/", title: "Old" })): World => ({ tabs: [tab], active: "t1" });

/** The person opens `address` in t1; Papote's page reloads `after` ms later, the engine not loading yet. Answers t1, as the backend holds it. */
async function openThenReload(address: string, after = 0): Promise<WireTab> {
  vi.useFakeTimers();
  const tab = person(1, { url: "https://old.test/", title: "Old" });
  const w = onOld(tab);
  await start(backend(w));
  await send(field(), "submit", { value: address });
  const state = shell.state;
  shell.dispose();
  await settled();
  await vi.advanceTimersByTimeAsync(after);
  await start(backend(w), {}, state);
  return tab;
}

describe("a view started just after the person opened an address", () => {
  it("shows that address, with Stop and no mark of the page on screen, then follows its load and redirects", async () => {
    const t1 = await openThenReload("slow.test/docs");
    expect(bar()).toBe("https://slow.test/docs");
    expect(badges()).toEqual([]);
    expect(hasButton("Stop")).toBe(true);
    Object.assign(t1, { loading: true, loadingUrl: "https://slow.test/docs" });
    await poll();
    expect(bar()).toBe("https://slow.test/docs");
    t1.loadingUrl = "https://slow.test/docs/";
    await poll();
    expect(bar()).toBe("https://slow.test/docs/");
    expect(badges()).toEqual([]);
    Object.assign(t1, { loading: false, loadingUrl: undefined, url: "https://slow.test/docs/" });
    await poll();
    expect(bar()).toBe("https://slow.test/docs/");
    expect(badges()).toEqual(["Secure"]);
    expect(kept()).toBeUndefined();
  });

  it("spoof: never follows a load the page starts itself meanwhile, and gives the bar back to the page", async () => {
    const t1 = await openThenReload("slow.test");
    Object.assign(t1, { loading: true, loadingUrl: "https://bank.example/" });
    await poll();
    expect(bar()).toBe("https://old.test/");
    expect(badges()).toEqual(["Secure"]);
    t1.loadingUrl = "https://slow.test/";
    await poll();
    expect(bar()).toBe("https://old.test/");
    expect(kept()).toBeUndefined();
  });

  it("gives the bar back to the page on screen when the load has not begun within a few seconds", async () => {
    await openThenReload("slow.test");
    expect(bar()).toBe("https://slow.test/");
    await vi.advanceTimersByTimeAsync(5000);
    expect(bar()).toBe("https://old.test/");
    expect(badges()).toEqual(["Secure"]);
    expect(hasButton("Reload")).toBe(true);
    expect(kept()).toBeUndefined();
  });

  it("lets it go on Stop: a load that begins after is not followed", async () => {
    const t1 = await openThenReload("slow.test");
    await press("Stop");
    expect(bar()).toBe("https://old.test/");
    expect(kept()).toBeUndefined();
    Object.assign(t1, { loading: true, loadingUrl: "https://slow.test/" });
    await poll();
    expect(bar()).toBe("https://old.test/");
  });

  it("shows nothing of a record too old, or of a tab no longer open", async () => {
    await openThenReload("slow.test", 6000);
    expect(bar()).toBe("https://old.test/");
    expect(badges()).toEqual(["Secure"]);
    shell.dispose();
    await settled();
    await start(backend(onOld()), {}, new Map<string, unknown>([[OPEN_KEY, { tab: "t9", url: "https://slow.test/", at: Date.now() }]]));
    expect(bar()).toBe("https://old.test/");
    expect(kept()).toBeUndefined();
  });
});

describe("the record of the person's open", () => {
  it("keeps the tab, the address the backend opens without its fragment, and when; never an address with credentials", async () => {
    vi.useFakeTimers();
    await start(backend(onOld()));
    const before = Date.now();
    await send(field(), "submit", { value: "slow.test/x?q=1#part" });
    expect(kept()).toEqual({ tab: "t1", url: "https://slow.test/x?q=1", at: expect.any(Number) as number });
    const { at } = kept() as { at: number };
    expect(at >= before && at <= Date.now()).toBe(true);
    await send(field(), "submit", { value: "https://user:pw@slow.test/" });
    expect(kept()).toBeUndefined();
  });
});
