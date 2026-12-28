// @vitest-environment jsdom
// The head of an inline proposal ("Edit by the agent", Accept, Reject) stays in sight
// (proposalView.ts). It is a block widget, as wide as the longest line, so in a file with a long
// line its buttons were out of the window: it now sticks after the gutters, as wide as the part
// of the scroller the text shows in, measured again when the editor is resized or the text
// changes; the stale head ("Out of date", Dismiss) is the same element. Its buttons stay clear of
// the marks drawn on the scroll bar's track, and the line numbers stay beside their lines: the
// space around the widgets is padding CodeMirror counts, and it reads the head's height again
// when the band changes.

import { EditorState } from "@codemirror/state";
import { BlockType, EditorView, lineNumbers } from "@codemirror/view";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { CMAP, FSCROLL } from "../src/editor/look";
import { freshProposal, proposalField, showProposal } from "../src/editor/proposals";
import { proposalView, visibleBand, type Settle } from "../src/editor/proposalView";
import { stubLayout } from "./editorMount";

const TEXT = `${"x".repeat(400)}\nshort\n`;
const GUTTERS = 40;

beforeAll(stubLayout);
afterEach(() => {
  vi.restoreAllMocks();
  document.body.innerHTML = "";
});

/** jsdom lays nothing out: the sizes the editor would have. */
function sized(el: Element, prop: "clientWidth" | "offsetWidth", value: () => number): void {
  Object.defineProperty(el, prop, { configurable: true, get: value });
}

function editor(wrap: boolean) {
  const settle = vi.fn<Settle>();
  const state = EditorState.create({ doc: TEXT, extensions: [lineNumbers(), proposalField, proposalView(settle), wrap ? EditorView.lineWrapping : []] });
  const view = new EditorView({ state, parent: document.body });
  let width = 500;
  let bar = 0;
  sized(view.scrollDOM, "clientWidth", () => width);
  sized(view.scrollDOM, "offsetWidth", () => width + bar);
  const gutters = view.scrollDOM.querySelector(".cm-gutters");
  if (!gutters) throw new Error("no gutters");
  sized(gutters, "offsetWidth", () => GUTTERS);
  const propose = () => {
    view.dispatch({ effects: showProposal.of(freshProposal("p1", "Edit by the agent", view.state.changes({ from: 0, to: 1, insert: "y" }), view.state.doc)) });
  };
  return { view, settle, propose, resize: (to: number, scrollBar = 0) => { width = to; bar = scrollBar; } };
}

/** What the head's CSS reads: where it sticks, and how wide it is. */
const band = (view: EditorView) => [view.scrollDOM.style.getPropertyValue("--cm-proposal-start"), view.scrollDOM.style.getPropertyValue("--cm-proposal-inline")];
const head = (view: EditorView) => view.dom.querySelector<HTMLElement>(".cm-proposal-head");
const buttons = (view: EditorView) => Array.from(head(view)?.querySelectorAll("button") ?? [], (b) => b.textContent);

/** A rule of the editor's styles, by its last selector; jsdom has no constructable style sheets, so CodeMirror writes its themes in <style> elements. */
function rule(selector: string): string {
  const css = Array.from(document.querySelectorAll("style"), (s) => s.textContent).join("\n");
  return new RegExp(`${selector.replace(".", "\\.")}\\s*\\{([^}]*)\\}`).exec(css)?.[1] ?? "";
}

describe("the part of the scroller the text shows in", () => {
  it("starts after the gutters and takes the rest", () => {
    expect(visibleBand(500, [12, 28])).toEqual({ start: 40, size: 460, bar: 0 });
    expect(visibleBand(500, [])).toEqual({ start: 0, size: 500, bar: 0 });
  });

  it("is never negative (an editor narrower than its gutters, or not laid out)", () => {
    expect(visibleBand(30, [40])).toEqual({ start: 40, size: 0, bar: 0 });
    expect(visibleBand(0, [])).toEqual({ start: 0, size: 0, bar: 0 });
  });

  it("tells how wide the scroller's own scroll bar is beside it", () => {
    expect(visibleBand(490, [40], 500)).toEqual({ start: 40, size: 450, bar: 10 });
    // An outer width not known (0, not laid out) is no bar, never a negative one.
    expect(visibleBand(490, [40], 0).bar).toBe(0);
  });
});

describe.each([["without line wrapping", false], ["with line wrapping", true]])("a proposal's head, %s", (_name, wrap) => {
  it("is as wide as the visible text, after the gutters, and follows a resize", async () => {
    const e = editor(wrap);
    expect(band(e.view)).toEqual(["", ""]);
    e.propose();
    await vi.waitFor(() => { expect(band(e.view)).toEqual(["40px", "460px"]); });
    expect(buttons(e.view)).toEqual(["Accept", "Reject"]);
    // Narrower (a pane dragged): the next measure the editor takes moves the head with it.
    e.resize(240);
    e.view.dispatch({ changes: { from: e.view.state.doc.length, insert: "z" } });
    await vi.waitFor(() => { expect(band(e.view)).toEqual(["40px", "200px"]); });
    e.view.destroy();
  });

  it("stays pinned once out of date", async () => {
    const e = editor(wrap);
    e.propose();
    await vi.waitFor(() => { expect(band(e.view)[1]).toBe("460px"); });
    e.resize(300);
    // An edit on the proposal's own line: it is stale now.
    e.view.dispatch({ changes: { from: 2, insert: "!" } });
    expect(head(e.view)?.dataset.stale).toBe("true");
    expect(buttons(e.view)).toEqual(["Dismiss"]);
    await vi.waitFor(() => { expect(band(e.view)).toEqual(["40px", "260px"]); });
    e.view.destroy();
  });
});

describe("a proposal's head", () => {
  it("is left as wide as the text while the editor has no size yet", async () => {
    const e = editor(false);
    e.propose();
    await vi.waitFor(() => { expect(band(e.view)[1]).toBe("460px"); });
    e.resize(0);
    e.view.dispatch({ changes: { from: e.view.state.doc.length, insert: "z" } });
    await vi.waitFor(() => { expect(band(e.view)).toEqual(["40px", ""]); });
    e.view.destroy();
  });

  it("is measured at once in an editor drawn with a proposal already there", async () => {
    const first = editor(false);
    first.propose();
    const again = new EditorView({ state: first.view.state, parent: document.body });
    sized(again.scrollDOM, "clientWidth", () => 320);
    await vi.waitFor(() => { expect(band(again)).toEqual(["0px", "320px"]); });
    first.view.destroy();
    again.destroy();
  });

  it("sticks to the inline start and lets its label wrap, in the editor's styles", () => {
    const e = editor(false);
    const style = rule(".cm-proposal-head");
    expect(style).toMatch(/position:\s*sticky/);
    expect(style).toMatch(/inset-inline-start:\s*var\(--cm-proposal-start/);
    expect(style).toMatch(/inline-size:\s*var\(--cm-proposal-inline/);
    expect(style).toMatch(/flex-wrap:\s*wrap/);
    e.view.destroy();
  });

  it("keeps its buttons clear of the marks drawn on the scroll bar's track", async () => {
    const e = editor(false);
    // The change map and the find bar's marks share the editor's last 0.6rem (look.ts).
    const rem = (classes: string, name: string) => Number(new RegExp(`(?:^| )${name}-\\[([\\d.]+)rem\\]`).exec(classes)?.[1] ?? 0);
    const track = Math.max(rem(FSCROLL, "inline"), rem(CMAP, "end") + rem(CMAP, "inline"));
    expect(track).toBeGreaterThan(0);
    const end = /padding-inline-end:\s*([^;]*)/.exec(rule(".cm-proposal-head"))?.[1] ?? "";
    expect(end).toContain(`${String(track)}rem`);
    // Less what the editor's own scroll bar already keeps free beside the text.
    expect(end).toContain("- var(--cm-proposal-bar");
    e.resize(490, 10);
    e.propose();
    await vi.waitFor(() => { expect(e.view.scrollDOM.style.getPropertyValue("--cm-proposal-bar")).toBe("10px"); });
    expect(band(e.view)).toEqual(["40px", "450px"]);
    e.view.destroy();
  });

  it("still tells the person's choice", () => {
    const e = editor(false);
    e.propose();
    head(e.view)?.querySelector("button")?.click();
    expect(e.settle).toHaveBeenCalledWith("p1", "accept");
    e.view.destroy();
  });
});

/**
 * The boxes a laid-out editor has, in a file shorter than the editor (the content is as tall as
 * the editor whatever its widgets are): lines 20px high, and a head's box 32px high, or 60px once
 * its band is too narrow for the label and the buttons on one row.
 */
function laidOut(view: EditorView): void {
  const wrapped = () => Number.parseFloat(view.scrollDOM.style.getPropertyValue("--cm-proposal-inline")) < 250;
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function box(this: Element) {
    if (this.classList.contains("cm-proposal-headBox")) return new DOMRect(0, 0, 500, wrapped() ? 60 : 32);
    if (this.classList.contains("cm-line")) return new DOMRect(0, 0, 500, 20);
    return this === view.dom || this === view.scrollDOM || this === view.contentDOM ? new DOMRect(0, 0, 500, 300) : new DOMRect(0, 0, 0, 0);
  });
}

/** The height CodeMirror holds for the head above the first line: what it moves the line numbers after it by. */
function heldHeight(view: EditorView): number {
  const block = view.lineBlockAt(0);
  const parts = typeof block.type === "number" ? [block] : block.type;
  return parts.find((b) => b.type === BlockType.WidgetBefore)?.height ?? -1;
}

describe("the line numbers beside a proposal", () => {
  it("count the space around its widgets: padding of their boxes, never a margin", () => {
    const e = editor(false);
    e.propose();
    expect(rule(".cm-proposal-headBox")).toMatch(/padding-block-start:/);
    expect(rule(".cm-proposal-addBox")).toMatch(/padding-block-end:/);
    // CodeMirror takes a block widget's height from its box, which leaves a margin out.
    for (const name of [".cm-proposal-headBox", ".cm-proposal-head", ".cm-proposal-addBox", ".cm-proposal-add"]) {
      expect(rule(name)).not.toBe("");
      expect(rule(name)).not.toMatch(/margin/);
    }
    const box = head(e.view)?.parentElement;
    expect(box?.className).toBe("cm-proposal-headBox");
    expect(box?.parentElement).toBe(e.view.contentDOM);
    const added = e.view.dom.querySelector(".cm-proposal-add")?.parentElement;
    expect(added?.className).toBe("cm-proposal-addBox");
    expect(added?.parentElement).toBe(e.view.contentDOM);
    e.view.destroy();
  });

  it("follow the head when a resize wraps its buttons, and when it unwraps them", async () => {
    const e = editor(false);
    laidOut(e.view);
    e.propose();
    await vi.waitFor(() => { expect(heldHeight(e.view)).toBe(32); });
    // Narrower, as a pane dragged: nothing is redrawn and the content keeps its height.
    e.resize(240);
    e.view.requestMeasure();
    await vi.waitFor(() => { expect(heldHeight(e.view)).toBe(60); });
    e.resize(500);
    e.view.requestMeasure();
    await vi.waitFor(() => { expect(heldHeight(e.view)).toBe(32); });
    e.view.destroy();
  });

  it("are right in an editor first drawn too narrow for the head's one row", async () => {
    const first = editor(false);
    first.propose();
    const again = new EditorView({ state: first.view.state, parent: document.body });
    sized(again.scrollDOM, "clientWidth", () => 240);
    laidOut(again);
    // The head is drawn as wide as the text, then pinned to the narrow band, where it wraps.
    await vi.waitFor(() => { expect(heldHeight(again)).toBe(60); });
    first.view.destroy();
    again.destroy();
  });
});
