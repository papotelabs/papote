// @vitest-environment jsdom
// What a plugin view chooses on `ui-diff` (DiffView.tsx): the component's own rows (the sides'
// labels or legend, the change bar) or its own, drawn from the event `current`; a boxed diff or one
// that fills its parent; wrapped lines or not. The defaults are the diff as it was: rows shown, a
// box. `resolve` keeps its bar whatever the view asks, since it holds Use a and Use b.

import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { CodeEditor } from "../src/editor/CodeEditor";
import { DiffView } from "../src/editor/DiffView";
import { cleanMounts, flush, keepTrack, mountPart, stubLayout, viewsIn, type Answer, type Mounted } from "./editorMount";

beforeAll(stubLayout);
afterEach(cleanMounts);

const A = "one\ntwo\nthree\nfour\n";
const B = "one\nTWO\nthree\nFOUR\n";
const open = (text: string): Answer => () => ({ version: "v1", size: text.length, lines: text.split("\n").length, eol: "\n", encoding: "utf-8", mode: "buffer", text });
const sides = { "ed.open": (args: Record<string, unknown>) => open(args.side === "a" ? A : B)(args) };

const diff = (props: Record<string, unknown> = {}): Mounted => mountPart(DiffView, "ui-diff", {
  path: "a.txt",
  a: { source: "ed", args: { side: "a" }, label: "Saved" },
  b: { source: "ed", args: { side: "b" }, label: "Now" },
  ...props,
}, sides);

/** The diff once its editors are drawn (two in split, one in inline). */
async function drawn(m: Mounted, views = 2): Promise<HTMLElement> {
  await vi.waitFor(() => { expect(viewsIn(m.host)).toHaveLength(views); });
  const box = m.host.querySelector<HTMLElement>(".ui-diff");
  if (!box) throw new Error("no diff");
  return box;
}

const currents = (m: Mounted): unknown[] => m.events.filter(([name]) => name === "current").map(([, payload]) => payload);

describe("ui-diff's own rows", () => {
  it("are drawn when the view says nothing: the sides' labels and the change bar", async () => {
    const box = await drawn(diff());
    expect([...box.querySelectorAll("[data-diff-side]")].map((el) => el.textContent)).toEqual(["Saved", "Now"]);
    expect(box.querySelector('[role="toolbar"]')?.textContent).toContain("2 changes");
    expect(box.querySelector('[data-diff-action="next"]')).not.toBeNull();
  });

  it("are left out with controls: false, in split and in inline, the text staying", async () => {
    const split = await drawn(diff({ controls: false }));
    expect(split.querySelector("[data-diff-side]")).toBeNull();
    expect(split.querySelector('[role="toolbar"]')).toBeNull();
    expect(split.querySelector("[data-diff-map]")).not.toBeNull();
    const inline = await drawn(diff({ controls: false, layout: "inline" }), 1);
    expect(inline.textContent).not.toContain("− Saved");
    expect(inline.querySelector('[role="toolbar"]')).toBeNull();
  });

  it("draw the legend in inline when shown", async () => {
    const inline = await drawn(diff({ layout: "inline" }), 1);
    expect(inline.textContent).toContain("− Saved");
    expect(inline.textContent).toContain("+ Now");
  });

  it("stay in resolve whatever the view asks: the bar holds Use a and Use b", async () => {
    const doc = "controls-doc";
    keepTrack(doc);
    const editor = mountPart(CodeEditor, "ui-code-editor", { doc, path: "a.txt", source: "ed" }, { "ed.open": open(B), "ed.live": () => ({ results: [] }) });
    await vi.waitFor(() => { expect(viewsIn(editor.host)).toHaveLength(1); });
    const box = await drawn(diff({ mode: "resolve", controls: false, b: { doc, label: "Yours" } }));
    expect(box.querySelector('[data-diff-action="use-a"]')?.textContent).toBe("Use Saved");
    expect(box.querySelector('[data-diff-action="use-b"]')?.textContent).toBe("Use Yours");
    expect(box.querySelectorAll("[data-diff-side]")).toHaveLength(2);
  });
});

describe("ui-diff's event current", () => {
  it("tells where the person is among the changes, once per move, rows shown or not", async () => {
    const m = diff({ controls: false });
    await drawn(m);
    expect(currents(m)).toEqual([{ index: -1, count: 2 }]);
    m.command("next-hunk");
    m.command("next-hunk");
    m.command("next-hunk");
    m.command("previous-hunk");
    await flush();
    expect(currents(m)).toEqual([{ index: -1, count: 2 }, { index: 0, count: 2 }, { index: 1, count: 2 }, { index: 0, count: 2 }, { index: 1, count: 2 }]);
    // `hunks` is told before it, as before.
    expect(m.events.findIndex(([name]) => name === "hunks")).toBeLessThan(m.events.findIndex(([name]) => name === "current"));
  });

  it("follows the person's own Next and a click on the change map", async () => {
    const m = diff();
    const box = await drawn(m);
    box.querySelector<HTMLButtonElement>('[data-diff-action="next"]')?.click();
    expect(currents(m).at(-1)).toEqual({ index: 0, count: 2 });
    box.querySelectorAll<HTMLButtonElement>("[data-diff-map] button")[1]?.click();
    expect(currents(m).at(-1)).toEqual({ index: 1, count: 2 });
    expect(box.querySelector('[role="status"]')?.textContent).toBe("Change 2 of 2");
  });

  it("tells the count going down as hunks are settled in resolve", async () => {
    const doc = "current-doc";
    keepTrack(doc);
    const editor = mountPart(CodeEditor, "ui-code-editor", { doc, path: "a.txt", source: "ed" }, { "ed.open": open(B), "ed.live": () => ({ results: [] }) });
    await vi.waitFor(() => { expect(viewsIn(editor.host)).toHaveLength(1); });
    const m = diff({ mode: "resolve", b: { doc, label: "Yours" } });
    await drawn(m);
    expect(currents(m)).toEqual([{ index: -1, count: 2 }]);
    m.command("use-all", { side: "b" });
    await vi.waitFor(() => { expect(currents(m).at(-1)).toEqual({ index: -1, count: 0 }); });
  });
});

describe("ui-diff's box", () => {
  it("is a bordered box of a set height when the view says nothing", async () => {
    const box = await drawn(diff());
    expect(box.hasAttribute("data-fill")).toBe(false);
    expect(box.className).toContain("block-[70dvh]");
    expect(box.className).toContain("border-border");
  });

  it("fills its parent with no box with fill: the text still scrolls inside it", async () => {
    const box = await drawn(diff({ fill: true }));
    expect(box.hasAttribute("data-fill")).toBe(true);
    expect(box.className).not.toContain("block-[70dvh]");
    expect(box.className).not.toContain("border");
    expect(box.className).toContain("flex-[1_1_0]!");
    expect(box.className).toContain("min-block-0");
    expect(box.className).toContain("overflow-clip");
  });
});

describe("ui-diff's wrap", () => {
  const wrapped = (m: Mounted): boolean[] => viewsIn(m.host).map((v) => v.contentDOM.classList.contains("cm-lineWrapping"));

  it("wraps long lines on both sides unless the view says wrap: false", async () => {
    const on = diff();
    expect((await drawn(on)).hasAttribute("data-wrap")).toBe(true);
    expect(wrapped(on)).toEqual([true, true]);
    const off = diff({ wrap: false });
    expect((await drawn(off)).hasAttribute("data-wrap")).toBe(false);
    expect(wrapped(off)).toEqual([false, false]);
  });
});
