// A click on a pushed notification in the service worker (src/push/click.ts): an open Papote
// window is focused and told, else one is opened at the place, on this origin only.

import { describe, expect, it } from "vitest";
import { openFromClick, placeUrl, windowFor, type WindowLike } from "../src/push/click";
import { PUSH_CLICK } from "../src/push/message";

const ORIGIN = "https://papote.example.test";

function win(over: Partial<WindowLike> & { log?: string[] } = {}): WindowLike & { told: unknown[] } {
  const told: unknown[] = [];
  return {
    url: `${ORIGIN}/w/dev`,
    focused: false,
    visibilityState: "hidden",
    frameType: "top-level",
    focus: () => { over.log?.push("focus"); return Promise.resolve(); },
    postMessage: (m: unknown) => { over.log?.push("post"); told.push(m); },
    ...over,
    told,
  };
}

describe("where a new window opens", () => {
  it("at the place, on this origin", () => {
    expect(placeUrl("/w/dev?c=c_1", ORIGIN)).toBe(`${ORIGIN}/w/dev?c=c_1`);
    expect(placeUrl("show:/settings/papote/notifications#dnd", ORIGIN)).toBe(`${ORIGIN}/settings/papote/notifications#dnd`);
    expect(placeUrl("/", ORIGIN)).toBe(`${ORIGIN}/`);
  });

  it("Home for anything that would leave it", () => {
    expect(placeUrl("//evil.example/x", ORIGIN)).toBe(`${ORIGIN}/`);
    expect(placeUrl("https://evil.example/", ORIGIN)).toBe(`${ORIGIN}/`);
    expect(placeUrl("http://[bad", ORIGIN)).toBe(`${ORIGIN}/`);
  });
});

describe("the window told", () => {
  it("is the focused one, else a visible one, else the first; never a frame or another origin", () => {
    const a = win();
    const b = win({ visibilityState: "visible" });
    const c = win({ focused: true });
    const frame = win({ focused: true, frameType: "nested" });
    const other = win({ focused: true, url: "https://evil.example/" });
    const broken = win({ focused: true, url: "not a url" });
    expect(windowFor([a, b, c, frame, other, broken], ORIGIN)).toBe(c);
    expect(windowFor([a, b, frame], ORIGIN)).toBe(b);
    expect(windowFor([a, frame], ORIGIN)).toBe(a);
    expect(windowFor([frame, other], ORIGIN)).toBeNull();
    expect(windowFor([win({ frameType: undefined })], ORIGIN)).not.toBeNull();
  });
});

describe("a click", () => {
  const click = { type: PUSH_CLICK, id: "n_1", href: "/w/dev?c=c_1" };

  it("focuses an open window, then tells it", async () => {
    const log: string[] = [];
    const w = win({ log });
    const opened: string[] = [];
    await openFromClick({ origin: ORIGIN, windows: () => Promise.resolve([w]), openWindow: (u) => { opened.push(u); return Promise.resolve(null); } }, click);
    expect(log).toEqual(["focus", "post"]);
    expect(w.told).toEqual([click]);
    expect(opened).toEqual([]);
  });

  it("tells it even when it cannot be focused", async () => {
    const w = win({ focus: () => Promise.reject(new Error("no activation")) });
    await openFromClick({ origin: ORIGIN, windows: () => Promise.resolve([w]), openWindow: () => Promise.resolve(null) }, click);
    expect(w.told).toEqual([click]);
  });

  it("opens a window at the place when none is open", async () => {
    const opened: string[] = [];
    await openFromClick({ origin: ORIGIN, windows: () => Promise.resolve([]), openWindow: (u) => { opened.push(u); return Promise.resolve(null); } }, click);
    expect(opened).toEqual([`${ORIGIN}/w/dev?c=c_1`]);
  });

  it("leads Home when what the notification holds is not a click", async () => {
    const opened: string[] = [];
    await openFromClick({ origin: ORIGIN, windows: () => Promise.resolve([]), openWindow: (u) => { opened.push(u); return Promise.resolve(null); } }, { type: PUSH_CLICK, href: "javascript:alert(1)", id: null });
    expect(opened).toEqual([`${ORIGIN}/`]);
  });
});
