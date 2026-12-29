// @vitest-environment jsdom
// The head of an inline proposal ("Edit by the agent", Accept, Reject; "Out of date", Dismiss once
// stale) stays in sight (proposalView.ts). A block widget is as wide as the longest line, so in a
// file with a long line its buttons were out of the window: it sticks after the gutters, as wide
// as the part of the scroller the text shows in, clear of the marks on the scroll bar's track. The
// line numbers stay beside their lines: the space around the widgets is padding CodeMirror counts,
// and it reads the head's height again when the band changes.

import { EditorState } from "@codemirror/state";
import { BlockType, EditorView, lineNumbers } from "@codemirror/view";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { CMAP, FSCROLL } from "../src/editor/look";
import { freshProposal, proposalField, showProposal } from "../src/editor/proposals";
import { proposalView, visibleBand, type Settle } from "../src/editor/proposalView";
import { stubLayout } from "./editorMount";

const views: EditorView[] = [];
beforeAll(stubLayout);
afterEach(() => {
  for (const view of views.splice(0)) view.destroy();
  vi.restoreAllMocks();
  document.body.innerHTML = "";
});

/** jsdom lays nothing out: the sizes the editor would have. */
function sized(el: Element, prop: "clientWidth" | "offsetWidth", value: () => number): void {
  Object.defineProperty(el, prop, { configurable: true, get: value });
}

/** An editor 500px wide, 40px of it gutters, with a proposal on its first line, longer than the editor. */
function editor(wrap = false) {
  const settle = vi.fn<Settle>();
  const doc = `${"x".repeat(400)}\nshort\n`;
  const state = EditorState.create({ doc, extensions: [lineNumbers(), proposalField, proposalView(settle), wrap ? EditorView.lineWrapping : []] });
  const view = new EditorView({ state, parent: document.body });
  views.push(view);
  let width = 500;
  let bar = 0;
  sized(view.scrollDOM, "clientWidth", () => width);
  sized(view.scrollDOM, "offsetWidth", () => width + bar);
  const gutters = view.scrollDOM.querySelector(".cm-gutters");
  if (!gutters) throw new Error("no gutters");
  sized(gutters, "offsetWidth", () => 40);
  view.dispatch({ effects: showProposal.of(freshProposal("p1", "Edit by the agent", view.state.changes({ from: 0, to: 1, insert: "y" }), view.state.doc)) });
  return { view, settle, resize: (to: number, scrollBar = 0) => { width = to; bar = scrollBar; } };
}

/** What the head's CSS reads: where it sticks, how wide it is, and the scroll bar beside it. */
const band = (view: EditorView) => ["start", "inline", "bar"].map((name) => view.scrollDOM.style.getPropertyValue(`--cm-proposal-${name}`));
const head = (view: EditorView) => view.dom.querySelector<HTMLElement>(".cm-proposal-head");
const buttons = (view: EditorView) => Array.from(head(view)?.querySelectorAll("button") ?? [], (b) => b.textContent);

/** A rule of the editor's styles, by its last selector; jsdom has no constructable style sheets, so CodeMirror writes its themes in <style> elements. */
function rule(selector: string): string {
  const css = Array.from(document.querySelectorAll("style"), (s) => s.textContent).join("\n");
  for (let at = css.indexOf(selector); at !== -1; at = css.indexOf(selector, at + 1)) {
    const body = /^\s*\{([^}]*)\}/.exec(css.slice(at + selector.length));
    if (body) return body[1] ?? "";
  }
  return "";
}

/** The rem of the first class of `classes` written `<name>-[<n>rem]` (`inline-[0.6rem]`), or 0. */
function rem(classes: string, name: string): number {
  const head = `${name}-[`;
  for (let at = classes.indexOf(head); at !== -1; at = classes.indexOf(head, at + 1)) {
    if (at > 0 && classes[at - 1] !== " ") continue;
    const value = /^([\d.]+)rem\]/.exec(classes.slice(at + head.length));
    if (value) return Number(value[1]);
  }
  return 0;
}

/** The boxes a laid-out editor has: lines 20px high, and a head's box 32px high, or 60px once its band is too narrow for one row. */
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

describe("a proposal's head", () => {
  it("is in a band that starts after the gutters and takes the rest, beside the scroll bar, never negative", () => {
    expect(visibleBand(500, [12, 28])).toEqual({ start: 40, size: 460, bar: 0 });
    expect(visibleBand(490, [40], 500)).toEqual({ start: 40, size: 450, bar: 10 });
    // An editor narrower than its gutters, and an outer width not known (not laid out).
    expect(visibleBand(30, [40])).toEqual({ start: 40, size: 0, bar: 0 });
    expect(visibleBand(490, [], 0)).toEqual({ start: 0, size: 490, bar: 0 });
  });

  it.each([["without", false], ["with", true]])("is as wide as the visible text, %s line wrapping, resized or out of date", async (_name, wrap) => {
    const e = editor(wrap);
    await vi.waitFor(() => { expect(band(e.view)).toEqual(["40px", "460px", "0px"]); });
    expect(buttons(e.view)).toEqual(["Accept", "Reject"]);
    head(e.view)?.querySelector("button")?.click();
    expect(e.settle).toHaveBeenCalledWith("p1", "accept");
    // Narrower, with a scroll bar (a pane dragged): the next measure the editor takes moves the head with it.
    e.resize(240, 10);
    e.view.dispatch({ changes: { from: e.view.state.doc.length, insert: "z" } });
    await vi.waitFor(() => { expect(band(e.view)).toEqual(["40px", "200px", "10px"]); });
    // An edit on the proposal's own line: stale, it stays pinned.
    e.resize(300);
    e.view.dispatch({ changes: { from: 2, insert: "!" } });
    expect([head(e.view)?.dataset.stale, buttons(e.view)]).toEqual(["true", ["Dismiss"]]);
    await vi.waitFor(() => { expect(band(e.view)).toEqual(["40px", "260px", "0px"]); });
    // No size yet: the head is left as wide as the text.
    e.resize(0);
    e.view.dispatch({ changes: { from: e.view.state.doc.length, insert: "z" } });
    await vi.waitFor(() => { expect(band(e.view)).toEqual(["40px", "", "0px"]); });
  });

  it("sticks to the inline start, clear of the marks on the scroll bar's track, the space around it padding, in the editor's styles", () => {
    const { view } = editor();
    const style = rule(".cm-proposal-head");
    expect(style).toMatch(/position:\s*sticky/);
    expect(style).toMatch(/inset-inline-start:\s*var\(--cm-proposal-start/);
    expect(style).toMatch(/inline-size:\s*var\(--cm-proposal-inline/);
    // The change map and the find bar's marks share the editor's last 0.6rem (look.ts), less what the scroll bar keeps free.
    const track = Math.max(rem(FSCROLL, "inline"), rem(CMAP, "end") + rem(CMAP, "inline"));
    expect(track).toBeGreaterThan(0);
    expect(style).toMatch(new RegExp(`padding-inline-end:[^;]*${String(track)}rem[^;]*- var\\(--cm-proposal-bar`));
    // The widgets' boxes: CodeMirror takes a block widget's height from its box, which leaves a margin out.
    expect(rule(".cm-proposal-headBox")).toMatch(/padding-block-start:/);
    expect(rule(".cm-proposal-addBox")).toMatch(/padding-block-end:/);
    const rules = [".cm-proposal-headBox", ".cm-proposal-head", ".cm-proposal-addBox", ".cm-proposal-add"].map(rule);
    expect(rules.filter((r) => r === "" || r.includes("margin"))).toEqual([]);
    expect(head(view)?.parentElement?.className).toBe("cm-proposal-headBox");
    expect(view.dom.querySelector(".cm-proposal-add")?.parentElement?.className).toBe("cm-proposal-addBox");
  });
});

describe("the line numbers beside a proposal", () => {
  it("follow the head when a resize wraps its buttons, and when it unwraps them", async () => {
    const e = editor();
    laidOut(e.view);
    await vi.waitFor(() => { expect(heldHeight(e.view)).toBe(32); });
    // Narrower, as a pane dragged (nothing is redrawn and the content keeps its height), then wide again.
    for (const [width, height] of [[240, 60], [500, 32]] as const) {
      e.resize(width);
      e.view.requestMeasure();
      await vi.waitFor(() => { expect(heldHeight(e.view)).toBe(height); });
    }
  });

  it("are right in an editor first drawn with a proposal, too narrow for the head's one row", async () => {
    const again = new EditorView({ state: editor().view.state, parent: document.body });
    views.push(again);
    sized(again.scrollDOM, "clientWidth", () => 240);
    laidOut(again);
    // Measured at once (this editor's gutters have no size): the head, drawn as wide as the text, is pinned to the narrow band, where it wraps.
    await vi.waitFor(() => { expect([band(again), heldHeight(again)]).toEqual([["0px", "240px", "0px"], 60]); });
  });
});
