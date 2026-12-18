// @vitest-environment jsdom
// Back and Forward from the editor (editor/placeHistory.ts): Alt+Left and Alt+Right and the mouse's
// back and forward buttons send `history` to a view that listens, and are left alone for any other.

import { EditorState } from "@codemirror/state";
import { EditorView, runScopeHandlers } from "@codemirror/view";
import { afterEach, describe, expect, it } from "vitest";
import { placeHistory } from "../src/editor/placeHistory";

const views: EditorView[] = [];

function draw(listening: boolean): { view: EditorView; events: [string, unknown][] } {
  const events: [string, unknown][] = [];
  const view = new EditorView({
    state: EditorState.create({ doc: "abc", extensions: [placeHistory((name) => listening && name === "history", (name, payload) => { events.push([name, payload]); })] }),
    parent: document.body,
  });
  views.push(view);
  return { view, events };
}

afterEach(() => { for (const v of views.splice(0)) v.destroy(); document.body.innerHTML = ""; });

const key = (view: EditorView, k: string) => runScopeHandlers(view, new KeyboardEvent("keydown", { key: k, altKey: true }), "editor");

describe("the keys", () => {
  it("Alt+Left goes back and Alt+Right forward, for a view that listens", () => {
    const { view, events } = draw(true);
    expect(key(view, "ArrowLeft")).toBe(true);
    expect(key(view, "ArrowRight")).toBe(true);
    expect(events).toEqual([["history", { direction: "back" }], ["history", { direction: "forward" }]]);
  });

  it("are left to CodeMirror for a view that does not listen", () => {
    const { view, events } = draw(false);
    expect(key(view, "ArrowLeft")).toBe(false);
    expect(events).toEqual([]);
  });
});

describe("the mouse's buttons", () => {
  const press = (view: EditorView, type: "mousedown" | "mouseup", button: number) => {
    const e = new MouseEvent(type, { button, bubbles: true, cancelable: true });
    view.contentDOM.dispatchEvent(e);
    return e;
  };

  it("send `history` on release, holding back the window's own navigation", () => {
    const { view, events } = draw(true);
    expect(press(view, "mousedown", 3).defaultPrevented).toBe(true);
    expect(press(view, "mouseup", 3).defaultPrevented).toBe(true);
    expect(press(view, "mousedown", 4).defaultPrevented).toBe(true);
    press(view, "mouseup", 4);
    expect(events).toEqual([["history", { direction: "back" }], ["history", { direction: "forward" }]]);
  });

  it("leave the other buttons, and a view that does not listen, alone", () => {
    const listening = draw(true);
    expect(press(listening.view, "mouseup", 0).defaultPrevented).toBe(false);
    expect(press(listening.view, "mouseup", 1).defaultPrevented).toBe(false);
    expect(listening.events).toEqual([]);
    const deaf = draw(false);
    expect(press(deaf.view, "mouseup", 3).defaultPrevented).toBe(false);
    expect(deaf.events).toEqual([]);
  });
});
