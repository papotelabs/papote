// @vitest-environment jsdom
// The head of an inline proposal ("Edit by the agent", Accept, Reject) stays in sight
// (proposalView.ts). It is a block widget, as wide as the longest line, so in a file with a long
// line its buttons were out of the window: it now sticks after the gutters, as wide as the part
// of the scroller the text shows in, measured again when the editor is resized or the text
// changes; the stale head ("Out of date", Dismiss) is the same element.

import { EditorState } from "@codemirror/state";
import { EditorView, lineNumbers } from "@codemirror/view";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { freshProposal, proposalField, showProposal } from "../src/editor/proposals";
import { proposalView, visibleBand, type Settle } from "../src/editor/proposalView";
import { stubLayout } from "./editorMount";

const TEXT = `${"x".repeat(400)}\nshort\n`;
const GUTTERS = 40;

beforeAll(stubLayout);
afterEach(() => { document.body.innerHTML = ""; });

/** jsdom lays nothing out: the sizes the editor would have. */
function sized(el: Element, prop: "clientWidth" | "offsetWidth", value: () => number): void {
  Object.defineProperty(el, prop, { configurable: true, get: value });
}

function editor(wrap: boolean) {
  const settle = vi.fn<Settle>();
  const state = EditorState.create({ doc: TEXT, extensions: [lineNumbers(), proposalField, proposalView(settle), wrap ? EditorView.lineWrapping : []] });
  const view = new EditorView({ state, parent: document.body });
  let width = 500;
  sized(view.scrollDOM, "clientWidth", () => width);
  const gutters = view.scrollDOM.querySelector(".cm-gutters");
  if (!gutters) throw new Error("no gutters");
  sized(gutters, "offsetWidth", () => GUTTERS);
  const propose = () => {
    view.dispatch({ effects: showProposal.of(freshProposal("p1", "Edit by the agent", view.state.changes({ from: 0, to: 1, insert: "y" }), view.state.doc)) });
  };
  return { view, settle, propose, resize: (to: number) => { width = to; } };
}

/** What the head's CSS reads: where it sticks, and how wide it is. */
const band = (view: EditorView) => [view.scrollDOM.style.getPropertyValue("--cm-proposal-start"), view.scrollDOM.style.getPropertyValue("--cm-proposal-inline")];
const head = (view: EditorView) => view.dom.querySelector<HTMLElement>(".cm-proposal-head");
const buttons = (view: EditorView) => Array.from(head(view)?.querySelectorAll("button") ?? [], (b) => b.textContent);

describe("the part of the scroller the text shows in", () => {
  it("starts after the gutters and takes the rest", () => {
    expect(visibleBand(500, [12, 28])).toEqual({ start: 40, size: 460 });
    expect(visibleBand(500, [])).toEqual({ start: 0, size: 500 });
  });

  it("is never negative (an editor narrower than its gutters, or not laid out)", () => {
    expect(visibleBand(30, [40])).toEqual({ start: 40, size: 0 });
    expect(visibleBand(0, [])).toEqual({ start: 0, size: 0 });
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
    // jsdom has no constructable style sheets: CodeMirror writes its themes in <style> elements.
    const css = Array.from(document.querySelectorAll("style"), (s) => s.textContent).join("\n");
    const rule = /\.cm-proposal-head\s*\{([^}]*)\}/.exec(css)?.[1] ?? "";
    expect(rule).toMatch(/position:\s*sticky/);
    expect(rule).toMatch(/inset-inline-start:\s*var\(--cm-proposal-start/);
    expect(rule).toMatch(/inline-size:\s*var\(--cm-proposal-inline/);
    expect(rule).toMatch(/flex-wrap:\s*wrap/);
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
