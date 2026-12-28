// @vitest-environment jsdom
// A rail item's tooltip (ui/lib/Rail.tsx) kept apart for the pointer and the keyboard, and tied to
// its button: the pointer passing over a focused item does not take its tooltip away, and when a
// pane goes away (`Index` keeps the buttons by place) the tooltip neither moves to another button
// nor shows late for one that is gone.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Rail, RAIL_TIP_DELAY_MS, type RailEntry } from "../src/ui/lib/Rail";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  vi.useRealTimers();
  vi.restoreAllMocks();
});

const entry = (key: string): RailEntry => ({ key, label: key.toUpperCase() });

function rail(keys: string[]) {
  vi.useFakeTimers();
  const [items, setItems] = createSignal(keys.map(entry));
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(Rail, { label: "Panes", get items() { return items(); } }), host);
  const buttons = () => [...host.querySelectorAll<HTMLButtonElement>("button.ui-rail-item")];
  /** The place and the label of each button whose tooltip shows. */
  const shown = () => buttons().flatMap((b, i) => (b.querySelector(".ui-rail-tip[data-shown]") ? [`${String(i)}:${b.dataset.key ?? ""}`] : []));
  const point = (i: number, type: "pointerenter" | "pointerleave" | "pointerdown") => buttons()[i]?.dispatchEvent(new Event(type, { bubbles: type === "pointerdown" }));
  return { buttons, shown, point, setItems };
}

describe("a rail item's tooltip with the keyboard", () => {
  it("stays on the focused item while the pointer passes over and leaves, until a blur, a press or Escape", () => {
    const r = rail(["files", "chat"]);
    vi.spyOn(Element.prototype, "matches").mockImplementation((selector) => selector === ":focus-visible");
    r.buttons()[0]?.focus();
    expect(r.shown()).toEqual(["0:files"]);
    r.point(0, "pointerenter");
    r.point(0, "pointerleave");
    expect(r.shown()).toEqual(["0:files"]);
    // The pointer resting on another item shows that one's, then gives the focused one back.
    r.point(1, "pointerenter");
    vi.advanceTimersByTime(RAIL_TIP_DELAY_MS);
    expect(r.shown()).toEqual(["1:chat"]);
    r.point(1, "pointerleave");
    expect(r.shown()).toEqual(["0:files"]);
    r.buttons()[0]?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(r.shown()).toEqual([]);
    r.buttons()[1]?.focus();
    r.point(1, "pointerdown");
    expect(r.shown()).toEqual([]);
  });
});

describe("a rail item's tooltip when a pane goes away", () => {
  it("stays on the button under the pointer, not on the one that now holds the item", () => {
    const r = rail(["files", "chat", "wiki"]);
    r.point(1, "pointerenter");
    vi.advanceTimersByTime(RAIL_TIP_DELAY_MS);
    expect(r.shown()).toEqual(["1:chat"]);
    // Files goes: the button under the pointer now holds Wiki, and Chat moved to the first.
    r.setItems(["chat", "wiki"].map(entry));
    expect(r.shown()).toEqual(["1:wiki"]);
  });

  it("never shows late for a button that is gone", () => {
    const r = rail(["files", "chat", "wiki"]);
    r.point(2, "pointerenter");
    // Chat goes before the wait is over: the pointer's button is gone, and Wiki moved to another.
    r.setItems(["files", "wiki"].map(entry));
    vi.advanceTimersByTime(RAIL_TIP_DELAY_MS);
    expect(r.shown()).toEqual([]);
    // A pane coming back in its place shows nothing either until the pointer comes.
    r.setItems(["files", "chat", "wiki"].map(entry));
    vi.advanceTimersByTime(RAIL_TIP_DELAY_MS);
    expect(r.shown()).toEqual([]);
  });

  it("goes with the focused button", () => {
    const r = rail(["files", "chat"]);
    vi.spyOn(Element.prototype, "matches").mockImplementation((selector) => selector === ":focus-visible");
    r.buttons()[1]?.focus();
    expect(r.shown()).toEqual(["1:chat"]);
    r.setItems([entry("files")]);
    r.setItems(["files", "chat"].map(entry));
    expect(r.shown()).toEqual([]);
  });
});
