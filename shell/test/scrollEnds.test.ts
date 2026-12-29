// @vitest-environment jsdom
// The messages' Go to the top and Go to the latest message (ui/dock/ScrollEnds.tsx): which show
// where, and what each press does to the scroll and to following the end.

import { createComponent, createRoot } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { EDGE, SHOW_TOP, ScrollEnds, createFollowEnd, endsOf, keepPlace, type FollowEnd } from "../src/ui/dock/ScrollEnds";

describe("where a list stands", () => {
  it("is at both ends when it does not scroll, or has no height", () => {
    expect(endsOf({ scrollTop: 0, scrollHeight: 300, clientHeight: 300 })).toEqual({ top: true, end: true, overflows: false });
    expect(endsOf({ scrollTop: 0, scrollHeight: 900, clientHeight: 0 })).toEqual({ top: true, end: true, overflows: false });
  });

  it("counts a few pixels from an end as at it, the follow's threshold", () => {
    expect(endsOf({ scrollTop: EDGE - 1, scrollHeight: 1000, clientHeight: 300 })).toEqual({ top: true, end: false, overflows: true });
    expect(endsOf({ scrollTop: 400, scrollHeight: 1000, clientHeight: 300 })).toEqual({ top: false, end: false, overflows: true });
    expect(endsOf({ scrollTop: 700 - EDGE + 1, scrollHeight: 1000, clientHeight: 300 })).toEqual({ top: false, end: true, overflows: true });
  });
});

/** A scroller jsdom lays out by hand: its heights set, `scrollTo` moving it at once and firing `scroll`. */
function scroller(height: { scroll: number; client: number }) {
  const el = document.createElement("div");
  el.tabIndex = 0;
  let top = 0;
  /** How many times something set the scroll. */
  const writes = { count: 0 };
  Object.defineProperties(el, {
    scrollHeight: { get: () => height.scroll },
    clientHeight: { get: () => height.client },
    scrollTop: {
      get: () => top,
      set: (v: number) => { writes.count += 1; top = Math.max(0, Math.min(v, height.scroll - height.client)); },
    },
  });
  const scrollTo = vi.fn((o: ScrollToOptions) => { el.scrollTop = o.top ?? 0; el.dispatchEvent(new Event("scroll")); });
  el.scrollTo = scrollTo as unknown as HTMLElement["scrollTo"];
  return { el, glide: scrollTo, height, writes };
}

/** The next frame: after the one a size change already asked for. */
const frame = () => new Promise<void>((done) => { requestAnimationFrame(() => { done(); }); });

/** A touch event whose first finger stands at `y`. */
function touchAt(name: string, y: number): Event {
  const e = new Event(name);
  Object.defineProperty(e, "touches", { value: { item: () => ({ clientY: y }) } });
  return e;
}

const sizes: (() => void)[] = [];
const observed: Element[] = [];
let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class {
    constructor(private readonly cb: () => void) {}
    observe(target: Element): void { sizes.push(this.cb); observed.push(target); }
    disconnect(): void { /* none */ }
  });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  sizes.length = 0;
  observed.length = 0;
  document.body.innerHTML = "";
});

function mount(height: { scroll: number; client: number }) {
  const s = scroller(height);
  document.body.append(s.el);
  const host = document.createElement("div");
  document.body.append(host);
  let follow!: FollowEnd;
  dispose = render(() => {
    follow = createFollowEnd(() => s.el);
    return createComponent(ScrollEnds, { follow, list: () => s.el });
  }, host);
  const button = (action: string) => host.querySelector<HTMLButtonElement>(`[data-action="${action}"]`);
  const away = (action: string) => button(action)?.hasAttribute("data-away");
  /** The browser moves the list on its own: scroll anchoring, sizes settling, a clamp. */
  const drift = (top: number) => { s.el.scrollTop = top; s.el.dispatchEvent(new Event("scroll")); };
  /** The person turns the wheel to `top`. */
  const scrollTo = (top: number) => {
    s.el.dispatchEvent(new WheelEvent("wheel", { deltaY: top - s.el.scrollTop }));
    drift(top);
  };
  /** The list grows to `scroll` px without a node added (a message gets its real size). */
  const grow = (scroll: number) => { s.height.scroll = scroll; for (const cb of sizes) cb(); };
  return { ...s, follow, button, away, scrollTo, drift, grow };
}

describe("the buttons", () => {
  it("are named, with a tooltip, and both away while the messages fit", () => {
    const m = mount({ scroll: 200, client: 300 });
    expect(m.button("to-top")?.getAttribute("aria-label")).toBe("Go to the top");
    expect(m.button("to-top")?.title).toBe("Go to the top");
    expect(m.button("to-end")?.getAttribute("aria-label")).toBe("Go to the latest message");
    expect(m.follow.ends().overflows).toBe(false);
    expect(m.away("to-top")).toBe(true);
    expect(m.away("to-end")).toBe(true);
    expect(m.button("to-end")?.className).toContain("invisible");
    // No strip under messages that fit.
    expect(m.button("to-end")?.closest("[data-scroll-ends]")?.className).toBe("hidden");
  });

  it("opens at the end: only Go to the top shows", () => {
    const m = mount({ scroll: 1000, client: 300 });
    expect(m.button("to-end")?.closest("[data-scroll-ends]")?.className).toContain("justify-end");
    expect(m.el.scrollTop).toBe(700);
    expect(m.away("to-top")).toBe(false);
    expect(m.away("to-end")).toBe(true);
  });

  it("shows both midway, and only Go to the latest message at the top", () => {
    const m = mount({ scroll: 1000, client: 300 });
    m.scrollTo(400);
    expect(m.away("to-top")).toBe(false);
    expect(m.away("to-end")).toBe(false);
    expect(m.follow.following()).toBe(false);
    m.scrollTo(0);
    expect(m.away("to-top")).toBe(true);
    expect(m.away("to-end")).toBe(false);
  });

  it("Go to the top scrolls up and stops following; new text leaves it there", async () => {
    const m = mount({ scroll: 1000, client: 300 });
    m.button("to-top")?.click();
    expect(m.glide).toHaveBeenLastCalledWith({ top: 0, behavior: "auto" });
    expect(m.el.scrollTop).toBe(0);
    expect(m.follow.following()).toBe(false);
    expect(document.activeElement).toBe(m.el);
    m.height.scroll = 1400;
    m.el.append(document.createElement("p"));
    // The observer's frame, then this one after it.
    await new Promise<void>((done) => { queueMicrotask(() => { requestAnimationFrame(() => { done(); }); }); });
    expect(m.el.scrollTop).toBe(0);
    expect(m.away("to-end")).toBe(false);
  });

  it("Go to the latest message scrolls down and follows the end again", async () => {
    const m = mount({ scroll: 1000, client: 300 });
    m.scrollTo(100);
    expect(m.follow.following()).toBe(false);
    m.button("to-end")?.click();
    expect(m.glide).toHaveBeenLastCalledWith({ top: 1000, behavior: "auto" });
    expect(m.el.scrollTop).toBe(700);
    expect(m.follow.following()).toBe(true);
    expect(m.away("to-end")).toBe(true);
    m.height.scroll = 1500;
    m.el.append(document.createElement("p"));
    await vi.waitFor(() => { expect(m.el.scrollTop).toBe(1200); });
    expect(m.away("to-end")).toBe(true);
  });

  it("keeps following through a glide's own scroll events, until the person scrolls", () => {
    const m = mount({ scroll: 1000, client: 300 });
    m.scrollTo(0);
    // A glide that has not landed yet: its first step is far from the end.
    m.glide.mockImplementationOnce(() => { m.el.scrollTop = 200; m.el.dispatchEvent(new Event("scroll")); });
    m.button("to-end")?.click();
    expect(m.follow.following()).toBe(true);
    m.el.dispatchEvent(new Event("wheel"));
    m.scrollTo(150);
    expect(m.follow.following()).toBe(false);
  });

  it("brings a list that grew to its end, though a scroll came before the frame", async () => {
    const m = mount({ scroll: 1000, client: 300 });
    m.height.scroll = 1600;
    m.el.append(document.createElement("p"));
    await Promise.resolve();
    // The view kept in place while the messages' sizes settle: far from the end now, still following.
    m.drift(650);
    expect(m.follow.following()).toBe(true);
    await vi.waitFor(() => { expect(m.el.scrollTop).toBe(1300); });
    expect(m.follow.following()).toBe(true);
  });

  it("Go to the top wins over a frame already asked to bring it to the end", async () => {
    const m = mount({ scroll: 1000, client: 300 });
    m.height.scroll = 1600;
    m.el.append(document.createElement("p"));
    await Promise.resolve();
    m.button("to-top")?.click();
    await new Promise<void>((done) => { requestAnimationFrame(() => { done(); }); });
    expect(m.el.scrollTop).toBe(0);
  });

  it("follows a panel shown again, and stops when the page brings a message into view", async () => {
    const m = mount({ scroll: 1000, client: 0 });
    expect(m.follow.ends().overflows).toBe(false);
    m.height.client = 300;
    for (const cb of sizes) cb();
    await vi.waitFor(() => { expect(m.el.scrollTop).toBe(700); });
    expect(m.follow.ends()).toEqual({ top: false, end: true, overflows: true });
    m.follow.unstick();
    expect(m.follow.following()).toBe(false);
  });
});

describe("the person scrolling up", () => {
  it("stops following at once, a few pixels from the end too, and a size change leaves the list there", async () => {
    const m = mount({ scroll: 1000, client: 300 });
    m.scrollTo(690);
    expect(m.follow.following()).toBe(false);
    m.grow(1100);
    await frame();
    expect(m.el.scrollTop).toBe(690);
  });

  it("cancels a frame already asked to bring the list to its end", async () => {
    const m = mount({ scroll: 1000, client: 300 });
    m.grow(1600);
    // The wheel turns; the glide it starts has not moved the list yet.
    m.el.dispatchEvent(new WheelEvent("wheel", { deltaY: -10 }));
    await frame();
    expect(m.el.scrollTop).toBe(700);
    expect(m.follow.following()).toBe(false);
  });

  it("stops following on a key that scrolls up, not one typed in a card's field", () => {
    const m = mount({ scroll: 1000, client: 300 });
    const field = document.createElement("textarea");
    m.el.append(field);
    field.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true }));
    expect(m.follow.following()).toBe(true);
    m.el.dispatchEvent(new KeyboardEvent("keydown", { key: "PageUp" }));
    expect(m.follow.following()).toBe(false);
  });

  it("stops following when a finger drags the messages down", () => {
    const m = mount({ scroll: 1000, client: 300 });
    m.el.dispatchEvent(touchAt("touchstart", 100));
    m.el.dispatchEvent(touchAt("touchmove", 90));
    expect(m.follow.following()).toBe(true);
    m.el.dispatchEvent(touchAt("touchmove", 104));
    expect(m.follow.following()).toBe(false);
    m.el.dispatchEvent(touchAt("touchend", 104));
  });

  it("stops following when the scroll bar is dragged up", () => {
    const m = mount({ scroll: 1000, client: 300 });
    m.el.dispatchEvent(new Event("pointerdown"));
    m.drift(680);
    expect(m.follow.following()).toBe(false);
    window.dispatchEvent(new Event("pointerup"));
  });

  it("follows again once the person comes back down to the end", async () => {
    const m = mount({ scroll: 1000, client: 300 });
    m.scrollTo(680);
    expect(m.follow.following()).toBe(false);
    m.scrollTo(690);
    expect(m.follow.following()).toBe(true);
    m.grow(1200);
    await vi.waitFor(() => { expect(m.el.scrollTop).toBe(900); });
  });

  it("follows again once at the very end, however it got there", () => {
    const m = mount({ scroll: 1000, client: 300 });
    m.scrollTo(500);
    m.drift(700);
    expect(m.follow.following()).toBe(true);
  });
});

describe("what is not the person scrolling up", () => {
  it("keeps following through a scroll of the browser's own, and a clamp as the list shrinks", async () => {
    const m = mount({ scroll: 1000, client: 300 });
    m.drift(500);
    expect(m.follow.following()).toBe(true);
    m.grow(1200);
    await vi.waitFor(() => { expect(m.el.scrollTop).toBe(900); });
    m.height.scroll = 1000;
    m.drift(700);
    expect(m.follow.following()).toBe(true);
  });

  it("keeps following through a click, a clamp during it, and a key that does not scroll", async () => {
    const m = mount({ scroll: 1000, client: 300 });
    const message = document.createElement("p");
    m.el.append(message);
    message.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    // A block closed by the click: the list shrinks and the browser clamps it, still at its end.
    m.height.scroll = 900;
    m.drift(600);
    window.dispatchEvent(new Event("pointerup"));
    m.el.dispatchEvent(new KeyboardEvent("keydown", { key: "c", ctrlKey: true }));
    expect(m.follow.following()).toBe(true);
    m.grow(1300);
    await vi.waitFor(() => { expect(m.el.scrollTop).toBe(1000); });
  });

  it("a wheel turned up at the top, or zooming, does not stop following", () => {
    const m = mount({ scroll: 200, client: 300 });
    m.el.dispatchEvent(new WheelEvent("wheel", { deltaY: -100 }));
    expect(m.follow.following()).toBe(true);
    m.height.scroll = 1000;
    m.drift(700);
    m.el.dispatchEvent(new WheelEvent("wheel", { deltaY: -100, ctrlKey: true }));
    expect(m.follow.following()).toBe(true);
  });
});

describe("keeping the reader's place", () => {
  it("moves the list by what was mounted above, where the browser did not", () => {
    const s = scroller({ scroll: 1000, client: 300 });
    s.el.scrollTop = 400;
    keepPlace(s.el, () => { s.height.scroll = 1500; });
    expect(s.el.scrollTop).toBe(900);
  });

  it("leaves it where scroll anchoring kept it already", () => {
    const s = scroller({ scroll: 1000, client: 300 });
    s.el.scrollTop = 400;
    keepPlace(s.el, () => {
      s.height.scroll = 1500;
      s.el.scrollTop = 900;
    });
    expect(s.el.scrollTop).toBe(900);
    // The anchoring's own move, and none after it.
    expect(s.writes.count).toBe(2);
  });

  it("without a list, only makes the change", () => {
    const change = vi.fn();
    keepPlace(undefined, change);
    expect(change).toHaveBeenCalledOnce();
  });
});

describe("content that grows without a node added", () => {
  const start = (s: ReturnType<typeof scroller>) => {
    document.body.append(s.el);
    dispose = render(() => { createFollowEnd(() => s.el); return null; }, document.createElement("div"));
  };

  it("observes the messages present at mount and keeps the end when one grows late", async () => {
    const s = scroller({ scroll: 1000, client: 300 });
    const message = document.createElement("div");
    s.el.append(message);
    start(s);
    expect(observed).toContain(s.el);
    expect(observed).toContain(message);
    // An image above settles: the list grows, nothing was added.
    s.height.scroll = 1400;
    for (const cb of sizes) cb();
    await vi.waitFor(() => { expect(s.el.scrollTop).toBe(1100); });
  });

  it("observes a message added later too", async () => {
    const s = scroller({ scroll: 1000, client: 300 });
    start(s);
    const added = document.createElement("div");
    s.el.append(added);
    await vi.waitFor(() => { expect(observed).toContain(added); });
  });
});

describe("a waiting card taller than the view", () => {
  /** A card at `top` px of the list's content, `height` tall, as the list's child. */
  const tallCard = (list: HTMLElement, top: number, height: number) => {
    const item = document.createElement("div");
    item.setAttribute(SHOW_TOP, "");
    item.getBoundingClientRect = () => ({ top: top - list.scrollTop, height } as DOMRect);
    list.append(item);
    return item;
  };

  it("comes into view from its top, once, and the end is followed again only from the end", async () => {
    const m = mount({ scroll: 1000, client: 300 });
    m.el.getBoundingClientRect = () => ({ top: 0, height: 300 } as DOMRect);
    m.height.scroll = 1600;
    tallCard(m.el, 800, 800);
    await vi.waitFor(() => { expect(m.el.scrollTop).toBe(800); });
    expect(m.follow.following()).toBe(false);
    // Its content settles: the list stays where it is.
    for (const cb of sizes) cb();
    await new Promise<void>((done) => { requestAnimationFrame(() => { done(); }); });
    expect(m.el.scrollTop).toBe(800);
    // The person goes to the latest message: it follows the end, the card is not shown again.
    m.button("to-end")?.click();
    expect(m.el.scrollTop).toBe(1300);
    m.height.scroll = 1700;
    m.el.append(document.createElement("p"));
    await vi.waitFor(() => { expect(m.el.scrollTop).toBe(1400); });
  });

  it("is followed to the end when it fits the view, or when the person already scrolled or typed", async () => {
    const m = mount({ scroll: 1000, client: 300 });
    m.el.getBoundingClientRect = () => ({ top: 0, height: 300 } as DOMRect);
    m.height.scroll = 1200;
    tallCard(m.el, 1000, 200);
    await vi.waitFor(() => { expect(m.el.scrollTop).toBe(900); });
    // The person types first: a card that grows taller is theirs to place.
    m.el.dispatchEvent(new Event("keydown"));
    m.height.scroll = 1500;
    const grown = m.el.lastElementChild;
    if (grown instanceof HTMLElement) grown.getBoundingClientRect = () => ({ top: 1000 - m.el.scrollTop, height: 500 } as DOMRect);
    for (const cb of sizes) cb();
    await vi.waitFor(() => { expect(m.el.scrollTop).toBe(1200); });
  });
});

describe("without a list", () => {
  it("does nothing", () => {
    createRoot((done) => {
      const follow = createFollowEnd(() => undefined);
      follow.toTop();
      follow.toEnd();
      expect(follow.ends()).toEqual({ top: true, end: true, overflows: false });
      done();
    });
  });
});
