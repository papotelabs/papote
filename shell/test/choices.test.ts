// The components added for the radio group, the list box, the picker chip, the pane rail and the
// splitter: the keys their lists and bar answer (ui/lib/roving.ts), the readers of their props
// (plugins/components.ts), and the tree's checks of their records against the contract.

import { describe, expect, it } from "vitest";
import { MAX_CHOICES, choiceOptionsOf, splitShareOf } from "../src/plugins/components";
import { ViewTree } from "../src/plugins/tree";
import { DRAG_SLOP, moveIndex, splitterDrag, splitterKey, typeaheadIndex } from "../src/ui/lib/roving";

const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: unknown[] = [], events: string[] = []) => ({
  id, kind: "element", tag, props, events, children,
});
const insert = (parent: string, index: number, node: unknown) => ({ op: "insert", parent, index, node });

describe("moveIndex", () => {
  it("moves along the list's own axis, wrapping at the ends", () => {
    expect(moveIndex(3, 0, "ArrowDown", "vertical")).toBe(1);
    expect(moveIndex(3, 2, "ArrowDown", "vertical")).toBe(0);
    expect(moveIndex(3, 0, "ArrowUp", "vertical")).toBe(2);
    expect(moveIndex(3, 0, "ArrowRight", "vertical")).toBeNull();
    expect(moveIndex(3, 0, "ArrowRight", "horizontal")).toBe(1);
    expect(moveIndex(3, 0, "ArrowDown", "horizontal")).toBeNull();
  });

  it("mirrors ← → right to left, and goes to the ends with Home and End", () => {
    expect(moveIndex(3, 0, "ArrowLeft", "horizontal", undefined, true)).toBe(1);
    expect(moveIndex(4, 2, "Home", "vertical")).toBe(0);
    expect(moveIndex(4, 1, "End", "vertical")).toBe(3);
  });

  it("skips what it may not land on, and answers null when nothing is left", () => {
    const off = new Set([1, 3]);
    const enabled = (i: number) => !off.has(i);
    expect(moveIndex(4, 0, "ArrowDown", "vertical", enabled)).toBe(2);
    expect(moveIndex(4, 2, "ArrowDown", "vertical", enabled)).toBe(0);
    expect(moveIndex(4, 0, "End", "vertical", enabled)).toBe(2);
    expect(moveIndex(2, 0, "ArrowDown", "vertical", () => false)).toBeNull();
    expect(moveIndex(0, -1, "ArrowDown", "vertical")).toBeNull();
  });

  it("starts from the last item when nothing has focus and ↑ is pressed", () => {
    expect(moveIndex(3, -1, "ArrowUp", "vertical")).toBe(2);
    expect(moveIndex(3, -1, "ArrowDown", "vertical")).toBe(0);
  });
});

describe("typeaheadIndex", () => {
  const labels = ["dev", "Docs", "écrire", "home"];
  it("finds the next label that starts with what was typed, case and accents aside", () => {
    expect(typeaheadIndex(labels, 0, "d")).toBe(1);
    expect(typeaheadIndex(labels, 1, "d")).toBe(0);
    expect(typeaheadIndex(labels, 0, "E")).toBe(2);
    expect(typeaheadIndex(labels, -1, "dev")).toBe(0);
  });

  it("answers null for no match, an empty search, or only disabled matches", () => {
    expect(typeaheadIndex(labels, 0, "z")).toBeNull();
    expect(typeaheadIndex(labels, 0, " ")).toBeNull();
    expect(typeaheadIndex(labels, 0, "h", (i) => i !== 3)).toBeNull();
  });
});

describe("the splitter", () => {
  const range = { value: 300, min: 256, max: 600, step: 16 };

  it("moves by a step, ten with Shift, and to the bounds with Home and End", () => {
    expect(splitterKey(range, { key: "ArrowRight", shiftKey: false }, "vertical", "before")).toBe(316);
    expect(splitterKey(range, { key: "ArrowLeft", shiftKey: true }, "vertical", "before")).toBe(256);
    expect(splitterKey(range, { key: "Home", shiftKey: false }, "vertical", "before")).toBe(256);
    expect(splitterKey(range, { key: "End", shiftKey: false }, "vertical", "before")).toBe(600);
    expect(splitterKey(range, { key: "ArrowDown", shiftKey: false }, "vertical", "before")).toBeNull();
    expect(splitterKey(range, { key: "Enter", shiftKey: false }, "vertical", "before")).toBeNull();
  });

  it("grows the region after the bar when the bar moves toward the start", () => {
    expect(splitterKey(range, { key: "ArrowLeft", shiftKey: false }, "vertical", "after")).toBe(316);
    expect(splitterKey(range, { key: "ArrowLeft", shiftKey: false }, "vertical", "after", true)).toBe(284);
    expect(splitterKey(range, { key: "ArrowDown", shiftKey: false }, "horizontal", "before")).toBe(316);
  });

  it("follows a drag within its bounds, in the caller's unit", () => {
    expect(splitterDrag(range, 300, -50, 1, "after")).toBe(350);
    expect(splitterDrag(range, 300, 1000, 1, "before")).toBe(600);
    expect(splitterDrag({ min: 10, max: 90 }, 50, 100, 0.25, "before")).toBe(75);
    expect(DRAG_SLOP).toBeGreaterThan(0);
  });

  it("reads a ui-splitter's share in percent, its bounds in order", () => {
    expect(splitShareOf({})).toEqual({ value: 50, min: 10, max: 90 });
    expect(splitShareOf({ value: 95 })).toEqual({ value: 90, min: 10, max: 90 });
    expect(splitShareOf({ value: 30, min: 40, max: 20 })).toEqual({ value: 30, min: 20, max: 40 });
    expect(splitShareOf({ value: "30", min: -5, max: Number.NaN })).toEqual({ value: 50, min: 0, max: 90 });
  });
});

describe("choiceOptionsOf", () => {
  it("keeps what can be drawn and leaves the rest out", () => {
    expect(choiceOptionsOf([
      { value: "a", label: "A", detail: "first", badge: "default", badgeTone: "primary", icon: "folder", disabled: true },
      { value: "b" },
      { label: "no value" },
      null,
      "c",
      { value: "d", badgeTone: "purple", detail: 3 },
    ])).toEqual([
      { value: "a", label: "A", detail: "first", badge: "default", badgeTone: "primary", icon: "folder", disabled: true },
      { value: "b", label: "b", detail: undefined, badge: undefined, badgeTone: undefined, icon: undefined, disabled: false },
      { value: "d", label: "d", detail: undefined, badge: undefined, badgeTone: "neutral", icon: undefined, disabled: false },
    ]);
    expect(choiceOptionsOf("a,b")).toEqual([]);
  });

  it("draws at most MAX_CHOICES", () => {
    const many = Array.from({ length: MAX_CHOICES + 10 }, (_, i) => ({ value: String(i) }));
    expect(choiceOptionsOf(many)).toHaveLength(MAX_CHOICES);
  });
});

describe("the tree", () => {
  it("accepts the new components with their props and events", () => {
    const tree = new ViewTree();
    const refused = tree.apply([
      insert("~", 0, el("r", "ui-radio-group", { label: "Channel", value: "stable", options: [{ value: "stable", label: "Stable", badge: "default" }] }, [], ["change"])),
      insert("~", 1, el("l", "ui-listbox", { label: "Workspace", options: [{ value: "dev", label: "dev", icon: "folder" }] }, [], ["change"])),
      insert("~", 2, el("c", "ui-chip", { caret: true, size: "large" }, [], ["press"])),
      insert("~", 3, el("k", "ui-checkbox", { label: "Tests", detail: "Run them", badge: "Recommended" }, [], ["change"])),
      insert("~", 4, el("rail", "ui-rail", { label: "Panes", side: "end" }, [
        el("i1", "ui-rail-item", { key: "files", label: "Files", icon: "folder", pressed: true, badge: "3", badgeTone: "danger" }),
        el("d", "ui-divider"),
        el("i2", "ui-rail-item", { key: "git", label: "Git", lent: true, detail: "lent by Git" }),
      ], ["select"])),
      insert("~", 5, el("s", "ui-splitter", { label: "Resize", value: 30, min: 20, max: 80, direction: "column" }, [el("a", "ui-stack"), el("b", "ui-stack")], ["change"])),
    ]);
    expect(refused).toEqual([]);
    expect(tree.nodes.rail).toMatchObject({ children: ["i1", "d", "i2"] });
    expect(tree.listens("s", "change")).toBe(true);
  });

  it("refuses a rail item outside a rail, another child in a rail, and unknown props", () => {
    const tree = new ViewTree();
    const refused = tree.apply([
      insert("~", 0, el("i", "ui-rail-item", { key: "x", label: "X" })),
      insert("~", 1, el("rail", "ui-rail", { label: "Panes" }, [el("b", "ui-button")])),
      insert("~", 2, el("l", "ui-listbox", { label: "x", options: [], multiple: true })),
      insert("~", 3, el("s", "ui-splitter", { label: "x", style: "width: 20px" })),
    ]);
    expect(refused).toHaveLength(4);
  });
});
