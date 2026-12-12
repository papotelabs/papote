// @vitest-environment jsdom
// A log's pointer and clipboard (wiki: Log widget, "Selection and copy", "Links"): the browser's
// selection pins its rows and is sent as `selection` (lines: 0 once gone), a copy is built from
// the model (time column included, hidden lines left out, unicode intact), a click opens a link
// unless the pointer dragged or text is selected, and the right-click menu acts on the row under it.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { MenuAction, MenuEntry } from "../src/ui/lib/contextMenu";
import { SEPARATOR } from "../src/ui/lib/contextMenu";
import { lines, makeHarness, selectRows, type Harness } from "./logKeysFakes";

vi.mock("../src/log/open", () => ({ openLogUrl: vi.fn(() => Promise.resolve("opened")) }));
const copyText = vi.hoisted(() => vi.fn((text: string) => Promise.resolve(text.length >= 0)));
vi.mock("../src/ui/lib/textMenu", () => ({ copyText }));

let h: Harness | undefined;
const use = (made: Harness): Harness => { h = made; return made; };
beforeEach(() => { copyText.mockClear(); copyText.mockImplementation(() => Promise.resolve(true)); });
afterEach(() => { h?.dispose(); h = undefined; });

/** A `copy` event with a clipboard that records what is set. */
function copyEvent(withData = true): { e: ClipboardEvent; data: Map<string, string> } {
  const data = new Map<string, string>();
  const e = new Event("copy", { cancelable: true }) as ClipboardEvent;
  const clipboardData = withData ? { setData: (type: string, text: string) => { data.set(type, text); } } : null;
  Object.defineProperty(e, "clipboardData", { value: clipboardData });
  return { e, data };
}
const pointer = (x: number, y: number) => new MouseEvent("pointerdown", { clientX: x, clientY: y }) as PointerEvent;
const click = (target: Element, x: number, y: number, button = 0) => {
  const e = new MouseEvent("click", { clientX: x, clientY: y, button, cancelable: true });
  Object.defineProperty(e, "target", { value: target });
  return e;
};
/** Marks the drawn link `i` of row `n` as LogRows does. */
function linkEl(scroller: HTMLElement, n: number, i: number): HTMLElement {
  const a = document.createElement("span");
  a.dataset.logLink = String(i);
  a.textContent = "link";
  scroller.querySelector(`[data-line="${String(n)}"] .log-x`)?.append(a);
  return a;
}
const entry = (all: MenuEntry[], id: string): MenuAction | undefined => all.find((e): e is MenuAction => e !== SEPARATOR && e.id === id && "run" in e);
const flush = () => new Promise((r) => setTimeout(r, 0));

describe("the browser's selection", () => {
  it("pins the rows of its two ends and sends their range, dropping a kept selection", () => {
    const { keys, ctx, draw, scroller, pins, sent } = use(makeHarness({ lines: lines(10) }));
    draw(1, 10);
    keys.select(1, 10);
    selectRows(scroller, 7, 2, 3, 1);
    keys.onSelection();
    expect(pins()).toEqual([7, 3]);
    expect(ctx.modelSel()).toBeNull();
    expect(sent.at(-1)).toEqual({ from: 3, to: 7, lines: 5 });
  });

  it("sends a selection within one line as that line", () => {
    const { keys, draw, scroller, sent } = use(makeHarness({ lines: ["héllo wörld 🎉"] }));
    draw(1, 1);
    selectRows(scroller, 1, 0, 1, 5);
    keys.onSelection();
    expect(sent).toEqual([{ from: 1, to: 1, lines: 1 }]);
  });

  it("unpins once the selection collapses or leaves the log, and says lines: 0 when one was here", () => {
    const { keys, draw, scroller, pins, sent } = use(makeHarness({ lines: lines(5) }));
    draw(1, 5);
    keys.onSelection();
    expect(sent).toEqual([]);
    selectRows(scroller, 1, 0, 2, 2);
    keys.onSelection();
    window.getSelection()?.collapseToStart();
    keys.onSelection();
    expect(pins()).toEqual([]);
    expect(sent.at(-1)).toEqual({ from: 0, to: 0, lines: 0 });
    const outside = document.createElement("p");
    outside.textContent = "elsewhere";
    document.body.append(outside);
    const count = sent.length;
    window.getSelection()?.selectAllChildren(outside);
    keys.onSelection();
    expect(sent).toHaveLength(count);
    outside.remove();
  });
});

describe("a kept selection after the browser's", () => {
  it("is not followed by lines: 0 when Ctrl A empties the browser's selection", () => {
    const { keys, draw, scroller, pins, sent } = use(makeHarness({ lines: lines(5) }));
    draw(1, 5);
    selectRows(scroller, 2, 0, 3, 1);
    keys.onSelection();
    keys.select(1, 5);
    keys.onSelection();
    expect(pins()).toEqual([]);
    expect(sent.at(-1)).toEqual({ from: 1, to: 5, lines: 5 });
  });
});

describe("copy", () => {
  it("copies the browser's selection from the model, with the time column, and says it", () => {
    const { keys, draw, scroller, said } = use(makeHarness({ lines: ["αβγ one", "δεζ two", "日本 three"], timestamps: "time" }));
    draw(1, 3);
    selectRows(scroller, 1, 4, 3, 2);
    const { e, data } = copyEvent();
    keys.onCopy(e);
    expect(e.defaultPrevented).toBe(true);
    expect(data.get("text/plain")).toBe("one\n00:00:01 δεζ two\n00:00:01 日本");
    expect(said).toEqual(["Copied 3 lines"]);
  });

  it("copies a kept selection whole, leaving out the lines the filter hides", () => {
    const { keys, said, filterBy } = use(makeHarness({ lines: ["keep 1", "drop 2", "keep 3"] }));
    filterBy("keep");
    keys.select(1, 3);
    const { e, data } = copyEvent();
    keys.onCopy(e);
    expect(data.get("text/plain")).toBe("keep 1\nkeep 3");
    expect(said).toEqual(["Copied 2 lines"]);
  });

  it("lets the browser copy when nothing here is selected, or without clipboard data", () => {
    const { keys } = use(makeHarness({ lines: lines(3) }));
    const none = copyEvent();
    keys.onCopy(none.e);
    expect(none.e.defaultPrevented).toBe(false);
    keys.select(1, 2);
    const bare = copyEvent(false);
    keys.onCopy(bare.e);
    expect(bare.e.defaultPrevented).toBe(false);
  });

  it("copies all shown lines without a selection, and says nothing when the clipboard refuses", async () => {
    const { keys, said } = use(makeHarness({ lines: ["a", "b"] }));
    keys.copyAll();
    await flush();
    expect(copyText).toHaveBeenLastCalledWith("a\nb");
    expect(said).toEqual(["Copied 2 lines"]);
    copyText.mockImplementation(() => Promise.resolve(false));
    keys.copyAll();
    await flush();
    expect(said).toHaveLength(1);
  });
});

describe("a click on a link", () => {
  it("opens it, by the main or the middle button", () => {
    const { keys, draw, scroller, emitted } = use(makeHarness({ lines: ["at src/lib.rs:3:4"] }));
    draw(1, 1);
    const a = linkEl(scroller, 1, 0);
    keys.onPointerDown(pointer(10, 10));
    const e = click(a, 12, 11);
    keys.onClick(e);
    expect(e.defaultPrevented).toBe(true);
    keys.onClick(click(a, 12, 11, 1));
    expect(emitted.filter((x) => x.name === "link")).toEqual([
      { name: "link", payload: { kind: "path", path: "src/lib.rs", resolved: "repo/src/lib.rs", line: 3, col: 4, text: "src/lib.rs:3:4", at: 1 } },
      { name: "link", payload: { kind: "path", path: "src/lib.rs", resolved: "repo/src/lib.rs", line: 3, col: 4, text: "src/lib.rs:3:4", at: 1 } },
    ]);
  });

  it("does not open after a drag, while text is selected, by the right button, or off a link", () => {
    const { keys, draw, scroller, emitted } = use(makeHarness({ lines: ["at src/lib.rs:3:4"] }));
    draw(1, 1);
    const a = linkEl(scroller, 1, 0);
    keys.onPointerDown(pointer(0, 0));
    keys.onClick(click(a, 0, 4));
    expect(emitted.filter((x) => x.name === "link")).toHaveLength(1);
    keys.onPointerDown(pointer(0, 0));
    keys.onClick(click(a, 3, 4));
    keys.onClick(click(a, 0, 0, 2));
    const plain = scroller.querySelector(".log-x");
    if (!plain) throw new Error("no row");
    const off = click(plain, 0, 0);
    keys.onClick(off);
    expect(off.defaultPrevented).toBe(false);
    selectRows(scroller, 1, 0, 1, 2);
    keys.onClick(click(a, 0, 0));
    expect(emitted.filter((x) => x.name === "link")).toHaveLength(1);
  });

  it("drops a kept selection on pointer down, and says lines: 0", () => {
    const { keys, ctx, sent } = use(makeHarness({ lines: lines(3) }));
    keys.select(1, 3);
    keys.onPointerDown(pointer(0, 0));
    expect(ctx.modelSel()).toBeNull();
    expect(sent.at(-1)).toEqual({ from: 0, to: 0, lines: 0 });
    const count = sent.length;
    keys.onPointerDown(pointer(0, 0));
    expect(sent).toHaveLength(count);
  });
});

describe("the right-click menu", () => {
  it("copies the line under the pointer, its link, and opens it", async () => {
    const { keys, draw, scroller, emitted } = use(makeHarness({ lines: ["one", "go https://example.com/b ✓"], timestamps: "time" }));
    draw(1, 2);
    const a = linkEl(scroller, 2, 0);
    const menu = keys.menu({ target: a } as unknown as Parameters<typeof keys.menu>[0]);
    entry(menu, "log-copy-line")?.run();
    entry(menu, "log-copy-link")?.run();
    entry(menu, "log-open-link")?.run();
    await flush();
    expect(copyText.mock.calls.map((c) => c[0])).toEqual(["00:00:01 go https://example.com/b ✓", "https://example.com/b"]);
    expect(emitted.some((x) => x.name === "link")).toBe(true);
    expect(entry(menu, "log-copy")?.disabled).toBe(true);
  });

  it("falls back to the current line off the rows, and copies the selection, all, or selects all", async () => {
    const { keys, ctx, scroller, said } = use(makeHarness({ lines: ["a", "b", "c"] }));
    ctx.setCursor(2);
    const facts = { target: scroller } as unknown as Parameters<typeof keys.menu>[0];
    entry(keys.menu(facts), "log-copy-line")?.run();
    entry(keys.menu(facts), "log-copy")?.run();
    entry(keys.menu(facts), "log-select-all")?.run();
    expect(ctx.modelSel()).toEqual({ from: 1, to: 3 });
    const sel = keys.menu(facts);
    expect(entry(sel, "log-copy")?.disabled).toBe(false);
    entry(sel, "log-copy")?.run();
    entry(sel, "log-copy-all")?.run();
    await flush();
    expect(copyText.mock.calls.map((c) => c[0])).toEqual(["b", "a\nb\nc", "a\nb\nc"]);
    expect(said.at(-1)).toBe("Copied 3 lines");
  });

  it("disables Copy line with no line under the pointer and no current line, on an empty log", () => {
    const { keys, scroller } = use(makeHarness());
    const menu = keys.menu({ target: scroller } as unknown as Parameters<typeof keys.menu>[0]);
    expect(entry(menu, "log-copy-line")?.disabled).toBe(true);
    expect(entry(menu, "log-copy-all")?.disabled).toBe(true);
    entry(menu, "log-copy-line")?.run();
    expect(copyText).not.toHaveBeenCalled();
  });
});
