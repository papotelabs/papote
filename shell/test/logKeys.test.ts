// @vitest-environment jsdom
// A log's keys (wiki: Log widget, "Accessibility", "Find and filter", "Links"): ↑ ↓, Page Up and
// Down move the current line and stop at the first and last row, from the screen's edge when
// there is none; Home and End (End follows); Enter on the current line's links (one opens, several
// offer a menu); Ctrl F, F3 and Shift F3, Esc; Ctrl A as a kept selection; keys with Alt or Ctrl
// that the log leaves alone.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { key, lines, makeHarness, type Harness } from "./logKeysFakes";

vi.mock("../src/log/open", () => ({ openLogUrl: vi.fn(() => Promise.resolve("opened")) }));

let h: Harness | undefined;
const use = (made: Harness): Harness => { h = made; return made; };
beforeEach(() => { vi.stubGlobal("requestAnimationFrame", (fn: FrameRequestCallback) => { fn(0); return 0; }); });
afterEach(() => { h?.dispose(); h = undefined; vi.unstubAllGlobals(); });

describe("the current line", () => {
  it("does nothing on an empty log, for every moving key", () => {
    const { keys, ctx, revealed } = use(makeHarness());
    for (const k of ["ArrowDown", "ArrowUp", "PageDown", "PageUp"]) {
      const e = key(k);
      keys.onKey(e);
      expect(e.defaultPrevented).toBe(true);
    }
    expect(ctx.cursor()).toBeNull();
    expect(revealed).toEqual([]);
  });

  it("starts at the first row on screen with ↓, and at the last with ↑", () => {
    const a = use(makeHarness({ lines: lines(50), screen: [10, 14] }));
    a.keys.onKey(key("ArrowDown"));
    expect(a.ctx.cursor()).toBe(11);
    expect(a.revealed.at(-1)).toEqual({ n: 11, align: "nearest", byPerson: true });
    a.dispose();
    const b = use(makeHarness({ lines: lines(50), screen: [10, 14] }));
    b.keys.onKey(key("ArrowUp"));
    expect(b.ctx.cursor()).toBe(15);
  });

  it("moves one row per key, repeated keys included, and stops at the first and last line", () => {
    const { keys, ctx } = use(makeHarness({ lines: lines(3) }));
    ctx.setCursor(2);
    keys.onKey(key("ArrowDown"));
    expect(ctx.cursor()).toBe(3);
    keys.onKey(key("ArrowDown", { repeat: true }));
    keys.onKey(key("ArrowDown", { repeat: true }));
    expect(ctx.cursor()).toBe(3);
    for (let i = 0; i < 5; i += 1) keys.onKey(key("ArrowUp", { repeat: true }));
    expect(ctx.cursor()).toBe(1);
  });

  it("moves a page of rows less one, and at least one row", () => {
    const big = use(makeHarness({ lines: lines(100), clientHeight: 200, rowH: 20 }));
    big.ctx.setCursor(1);
    big.keys.onKey(key("PageDown"));
    expect(big.ctx.cursor()).toBe(10);
    big.keys.onKey(key("PageUp"));
    expect(big.ctx.cursor()).toBe(1);
    big.ctx.setCursor(95);
    big.keys.onKey(key("PageDown"));
    expect(big.ctx.cursor()).toBe(100);
    big.dispose();
    const tiny = use(makeHarness({ lines: lines(10), clientHeight: 10, rowH: 20 }));
    tiny.ctx.setCursor(5);
    tiny.keys.onKey(key("PageDown"));
    expect(tiny.ctx.cursor()).toBe(6);
    tiny.keys.onKey(key("PageUp"));
    expect(tiny.ctx.cursor()).toBe(5);
  });

  it("moves among the shown lines while filtered, from the screen's edge when the current line is hidden", () => {
    const { keys, ctx, filterBy } = use(makeHarness({ lines: ["a 1", "b 2", "a 3", "b 4", "a 5"], screen: [0, 2] }));
    filterBy("a");
    ctx.setCursor(1);
    keys.onKey(key("ArrowDown"));
    expect(ctx.cursor()).toBe(3);
    keys.onKey(key("ArrowDown"));
    expect(ctx.cursor()).toBe(5);
    ctx.setCursor(2);
    keys.onKey(key("ArrowDown"));
    expect(ctx.cursor()).toBe(1);
  });

  it("goes to the first line with Home, scrolled to the top, and to the last with End, which follows", () => {
    const { keys, ctx, scrolls, followCalls } = use(makeHarness({ lines: lines(20), following: false }));
    keys.onKey(key("Home"));
    expect(ctx.cursor()).toBe(1);
    expect(scrolls).toEqual([{ top: 0 }]);
    keys.onKey(key("End"));
    expect(ctx.cursor()).toBe(20);
    expect(followCalls).toEqual([{ on: true, by: "person" }]);
  });

  it("leaves no current line with Home or End on an empty log, and End still follows", () => {
    const { keys, ctx, followCalls } = use(makeHarness({ following: false }));
    ctx.setCursor(4);
    keys.onKey(key("Home"));
    expect(ctx.cursor()).toBeNull();
    ctx.setCursor(4);
    keys.onKey(key("End"));
    expect(ctx.cursor()).toBeNull();
    expect(followCalls).toEqual([{ on: true, by: "person" }]);
  });

  it("ignores keys with Ctrl, ⌘ or Alt, other keys, and keys when the log is not drawn", () => {
    const { keys, ctx } = use(makeHarness({ lines: lines(5) }));
    ctx.setCursor(3);
    for (const e of [key("ArrowDown", { ctrl: true }), key("ArrowDown", { meta: true }), key("ArrowUp", { alt: true }), key("End", { ctrl: true }), key("x"), key("Tab")]) {
      keys.onKey(e);
      expect(e.defaultPrevented).toBe(false);
    }
    expect(ctx.cursor()).toBe(3);
    const gone = makeHarness({ lines: lines(5), noScroller: true });
    gone.ctx.setCursor(3);
    const e = key("ArrowDown");
    gone.keys.onKey(e);
    expect(gone.ctx.cursor()).toBe(3);
    expect(e.defaultPrevented).toBe(false);
    gone.dispose();
  });

  it("moves with Shift held (no selection by keys)", () => {
    const { keys, ctx } = use(makeHarness({ lines: lines(5) }));
    ctx.setCursor(3);
    keys.onKey(key("ArrowDown", { shift: true }));
    expect(ctx.cursor()).toBe(4);
  });
});

describe("Enter on the current line", () => {
  it("does nothing without a current line, or on a line no longer held", () => {
    const { keys, ctx, said, emitted } = use(makeHarness({ lines: lines(3) }));
    keys.onKey(key("Enter"));
    ctx.setCursor(99);
    keys.onKey(key("Enter"));
    expect(said).toEqual([]);
    expect(emitted.filter((e) => e.name === "link")).toEqual([]);
  });

  it("says there is no link on a line without one, and on a divider", () => {
    const { keys, ctx, said, entry } = use(makeHarness({ lines: ["plain text, ünïcödé 🎉"] }));
    ctx.setCursor(1);
    keys.onKey(key("Enter"));
    entry.buffer.divider("https://example.com/not-a-link");
    ctx.setCursor(2);
    keys.onKey(key("Enter"));
    expect(said).toEqual(["No link on this line", "No link on this line"]);
  });

  it("opens the only link, with its words, after unicode text", async () => {
    const { keys, ctx, emitted } = use(makeHarness({ lines: ["→ 日本語 🎉 see https://example.com/a?q=1"] }));
    const { openLogUrl } = await import("../src/log/open");
    ctx.setCursor(1);
    keys.onKey(key("Enter"));
    expect(openLogUrl).toHaveBeenCalledWith("https://example.com/a?q=1");
    expect(emitted).toContainEqual({ name: "link", payload: { kind: "url", href: "https://example.com/a?q=1", text: "https://example.com/a?q=1", at: 1 } });
  });

  it("offers a menu of several links, placed under the row when it is drawn", () => {
    const { keys, ctx, linkChoice, draw, emitted } = use(makeHarness({ lines: ["https://example.com/x then src/main.rs:12:3"] }));
    ctx.setCursor(1);
    keys.onKey(key("Enter"));
    const choice = linkChoice();
    expect(choice?.n).toBe(1);
    expect(choice?.links.map((l) => l.text)).toEqual(["https://example.com/x", "src/main.rs:12:3"]);
    expect(choice?.at).toEqual({ x: 48, y: 0 });
    expect(emitted.filter((e) => e.name === "link")).toEqual([]);
    draw(1, 1);
    keys.onKey(key("Enter"));
    expect(linkChoice()?.at.x).toBe(48);
  });
});

describe("find", () => {
  it("opens with Ctrl F or ⌘ F (Shift too), never with Alt, and focuses the find field", async () => {
    const { keys, ctx } = use(makeHarness({ lines: lines(5) }));
    const field = document.createElement("input");
    field.value = "old";
    document.body.append(field);
    keys.setFindField(field);
    const alt = key("f", { ctrl: true, alt: true });
    keys.onWidgetKey(alt);
    expect(alt.defaultPrevented).toBe(false);
    expect(ctx.model.find().open).toBe(false);
    const e = key("F", { meta: true, shift: true });
    keys.onWidgetKey(e);
    expect(e.defaultPrevented).toBe(true);
    expect(ctx.model.find().open).toBe(true);
    await Promise.resolve();
    expect(document.activeElement).toBe(field);
    field.remove();
  });

  it("leaves F3 alone while find is closed or once handled", () => {
    const { keys, ctx } = use(makeHarness({ lines: ["err"] }));
    const closed = key("F3");
    keys.onWidgetKey(closed);
    expect(closed.defaultPrevented).toBe(false);
    keys.openFind("err", undefined, false);
    const handled = key("F3");
    handled.preventDefault();
    keys.onWidgetKey(handled);
    expect(ctx.cursor()).toBeNull();
  });

  it("steps forward with F3 and back with Shift F3, wrapping, and stops following on a jump", () => {
    const { keys, ctx, followCalls, revealSoon } = use(makeHarness({ lines: ["x", "err 2", "x", "err 4", "x"] }));
    keys.openFind("err", undefined, false);
    ctx.setCursor(1);
    keys.onWidgetKey(key("F3"));
    expect(ctx.cursor()).toBe(2);
    keys.onWidgetKey(key("F3"));
    expect(ctx.cursor()).toBe(4);
    keys.onWidgetKey(key("F3", { shift: true }));
    expect(ctx.cursor()).toBe(2);
    expect(revealSoon).toEqual([2, 4, 2]);
    expect(followCalls[0]).toEqual({ on: false, by: "person" });
  });

  it("starts from the first line on screen without a current line, and moves nothing without a match", () => {
    const { keys, ctx, followCalls } = use(makeHarness({ lines: ["err 1", "x", "err 3", "x"], screen: [1, 2] }));
    keys.openFind("err", undefined, false);
    keys.go(true);
    expect(ctx.cursor()).toBe(3);
    keys.openFind("nowhere", undefined, false);
    ctx.setCursor(null);
    keys.go(true);
    expect(ctx.cursor()).toBeNull();
    expect(followCalls).toHaveLength(1);
  });

  it("scrolls a far match sideways into view", () => {
    const { keys, scroller } = use(makeHarness({ lines: ["a".repeat(500) + " err"] }));
    const hit = document.createElement("span");
    hit.dataset.logHit = "current";
    scroller.append(hit);
    scroller.getBoundingClientRect = () => ({ left: 0, right: 400, width: 400, top: 0, bottom: 100, height: 100, x: 0, y: 0, toJSON: () => ({}) });
    hit.getBoundingClientRect = () => ({ left: 3000, right: 3030, width: 30, top: 0, bottom: 20, height: 20, x: 3000, y: 0, toJSON: () => ({}) });
    keys.openFind("err", undefined, false);
    keys.go(true);
    expect(scroller.scrollLeft).toBe(2800);
  });

  it("closes with Esc when nothing is selected, and Esc then does nothing", () => {
    const { keys, ctx, sent } = use(makeHarness({ lines: lines(3) }));
    keys.openFind("line", undefined, false);
    keys.onKey(key("Escape"));
    expect(ctx.model.find().open).toBe(false);
    keys.onKey(key("Escape"));
    expect(ctx.model.find().open).toBe(false);
    expect(sent).toEqual([]);
  });
});

describe("Ctrl A and Esc", () => {
  it("keeps every line as the selection, with Ctrl or ⌘, either case, and says it", () => {
    const { keys, ctx, sent, said, revealed } = use(makeHarness({ lines: lines(4) }));
    const e = key("A", { meta: true, shift: true });
    keys.onKey(e);
    expect(e.defaultPrevented).toBe(true);
    expect(ctx.modelSel()).toEqual({ from: 1, to: 4 });
    expect(sent).toEqual([{ from: 1, to: 4, lines: 4 }]);
    expect(said).toEqual(["Selected all 4 lines"]);
    expect(revealed.at(-1)).toEqual({ n: 1, align: "nearest", byPerson: false });
  });

  it("selects nothing in an empty log", () => {
    const { keys, ctx, sent, said } = use(makeHarness());
    keys.onKey(key("a", { ctrl: true }));
    expect(ctx.modelSel()).toBeNull();
    expect(sent).toEqual([]);
    expect(said).toEqual([]);
  });

  it("counts only the shown lines while filtered", () => {
    const { keys, sent, said, filterBy } = use(makeHarness({ lines: ["a", "b", "a", "b"] }));
    filterBy("a");
    keys.onKey(key("a", { ctrl: true }));
    expect(sent).toEqual([{ from: 1, to: 4, lines: 2 }]);
    expect(said).toEqual(["Selected all 2 lines"]);
  });

  it("selects nothing while the filter shows no line", () => {
    const { keys, ctx, sent, said, filterBy } = use(makeHarness({ lines: ["a", "b"] }));
    filterBy("zzz");
    keys.onKey(key("a", { ctrl: true }));
    expect(ctx.modelSel()).toBeNull();
    expect(sent).toEqual([]);
    expect(said).toEqual([]);
  });

  it("drops the kept selection with Esc before closing find, and says lines: 0", () => {
    const { keys, ctx, sent } = use(makeHarness({ lines: lines(3) }));
    keys.openFind("line", undefined, false);
    keys.onKey(key("a", { ctrl: true }));
    keys.onKey(key("Escape"));
    expect(ctx.modelSel()).toBeNull();
    expect(ctx.model.find().open).toBe(true);
    expect(sent.at(-1)).toEqual({ from: 0, to: 0, lines: 0 });
    keys.onKey(key("Escape"));
    expect(ctx.model.find().open).toBe(false);
  });
});

describe("select", () => {
  it("orders and clamps its ends to the lines held, and ignores a range outside them", () => {
    const { keys, ctx, sent } = use(makeHarness({ lines: lines(10) }));
    keys.select(8, 3);
    expect(ctx.modelSel()).toEqual({ from: 3, to: 8 });
    keys.select(-5, 50);
    expect(ctx.modelSel()).toEqual({ from: 1, to: 10 });
    keys.select(20, 30);
    expect(ctx.modelSel()).toEqual({ from: 1, to: 10 });
    expect(sent).toHaveLength(2);
  });

  it("closes find by the person, focusing the log", () => {
    const { keys, scroller } = use(makeHarness({ lines: lines(3) }));
    keys.openFind("line", undefined, false);
    keys.closeFind(true);
    expect(document.activeElement).toBe(scroller);
  });
});
