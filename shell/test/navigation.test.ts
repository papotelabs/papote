// The navigation family (ui/lib/nav): what a view's props become, the fit of a toolbar and of a
// breadcrumb, the filter of a picker, and the tree's rules for the new tags.

import { describe, expect, it } from "vitest";
import { breadcrumbFit, breadcrumbItemsOf, filterOptions, labelShown, pickerFilters, pickerWidthOf, splitOptionsOf, toolbarFit, toolbarItemsOf } from "../src/ui/lib/nav/navModel";
import { ViewTree } from "../src/plugins/tree";

const el = (id: string, tag: string, props: Record<string, unknown> = {}) => ({ id, kind: "element", tag, props, events: [], children: [] });
const insert = (node: unknown) => ({ op: "insert", parent: "~", index: 0, node });

describe("breadcrumbItemsOf", () => {
  it("keeps entries with a text key and takes the key for a missing label", () => {
    expect(breadcrumbItemsOf([{ key: "", label: "Wiki" }, { key: "a" }, { label: "no key" }, null, "x"])).toEqual([
      { key: "", label: "Wiki", icon: undefined },
      { key: "a", label: "a", icon: undefined },
    ]);
    expect(breadcrumbItemsOf("nope")).toEqual([]);
  });
  it("reads at most 100", () => {
    expect(breadcrumbItemsOf(Array.from({ length: 300 }, (_, i) => ({ key: String(i) })))).toHaveLength(100);
  });
});

describe("toolbarItemsOf", () => {
  it("reads the placement, drops a repeated key and a bad tone", () => {
    const items = toolbarItemsOf([
      { key: "a", label: "A", show: "auto", tone: "danger" },
      { key: "a", label: "again" },
      { key: "b", label: "B", show: "weird", tone: "pink", pressed: true },
      { label: "x" },
    ]);
    expect(items.map((i) => [i.key, i.show, i.tone, i.pressed])).toEqual([["a", "auto", "danger", undefined], ["b", "always", "neutral", true]]);
  });
  it("draws a label unless iconOnly and an icon", () => {
    expect(labelShown({ key: "a", label: "A", icon: "x", iconOnly: true })).toBe(false);
    expect(labelShown({ key: "a", label: "A", iconOnly: true })).toBe(true);
    expect(labelShown({ key: "a", label: "A", icon: "x" })).toBe(true);
  });
});

describe("toolbarFit", () => {
  const item = (show: "always" | "auto" | "menu", width = 40) => ({ show, width });
  it("keeps everything when it all fits and nothing is for the menu", () => {
    expect(toolbarFit([item("always"), item("auto")], 200, 30, 4)).toEqual([true, true]);
  });
  it("sends `menu` entries to the menu whatever the room", () => {
    expect(toolbarFit([item("always"), item("menu")], 500, 30, 4)).toEqual([true, false]);
  });
  it("folds the last `auto` entries first, making room for the overflow button", () => {
    // 3 entries of 40 and gaps of 4 take 128; 120 is too little: with the 30 px button, one stays out.
    expect(toolbarFit([item("always"), item("auto"), item("auto")], 120, 30, 4)).toEqual([true, true, false]);
    expect(toolbarFit([item("always"), item("auto"), item("auto")], 60, 30, 4)).toEqual([true, false, false]);
  });
  it("never folds an `always` entry", () => {
    expect(toolbarFit([item("always"), item("always")], 10, 30, 4)).toEqual([true, true]);
  });
});

describe("breadcrumbFit", () => {
  it("draws all steps when they fit", () => {
    expect(breadcrumbFit([50, 50, 50], 200, 20)).toBe(3);
  });
  it("folds from the first and always keeps the last", () => {
    expect(breadcrumbFit([50, 50, 50, 50], 130, 20)).toBe(2);
    expect(breadcrumbFit([50, 50, 50], 10, 20)).toBe(1);
    expect(breadcrumbFit([500], 10, 20)).toBe(1);
    expect(breadcrumbFit([], 10, 20)).toBe(0);
  });
});

describe("the picker", () => {
  it("filters on every word, ignoring case, over the label, detail and value", () => {
    const options = [{ value: "main", label: "main", detail: "default" }, { value: "feat/x", label: "Feature X" }];
    expect(filterOptions(options, "FEAT x").map((o) => o.value)).toEqual(["feat/x"]);
    expect(filterOptions(options, "default").map((o) => o.value)).toEqual(["main"]);
    expect(filterOptions(options, "  ")).toHaveLength(2);
    expect(filterOptions(options, "zzz")).toEqual([]);
  });
  it("filters by default only from nine options, and obeys the view's choice", () => {
    expect(pickerFilters(undefined, 8)).toBe(false);
    expect(pickerFilters(undefined, 9)).toBe(true);
    expect(pickerFilters(false, 50)).toBe(false);
    expect(pickerFilters(true, 1)).toBe(true);
  });
  it("keeps a width from 10 to 40 rem", () => {
    expect([pickerWidthOf(9), pickerWidthOf(10), pickerWidthOf(40), pickerWidthOf(41), pickerWidthOf("20")]).toEqual([undefined, 10, 40, undefined, undefined]);
  });
});

describe("splitOptionsOf", () => {
  it("keeps entries with a text key", () => {
    expect(splitOptionsOf([{ key: "stop", label: "Stop", danger: true }, { label: "x" }, 3]).map((o) => [o.key, o.danger])).toEqual([["stop", true]]);
  });
});

describe("the tree", () => {
  const accepts = (node: unknown) => new ViewTree().apply([insert(node)]);
  it("takes the new tags with their props", () => {
    expect(accepts(el("a", "ui-breadcrumb", { label: "Path", items: [] }))).toEqual([]);
    expect(accepts(el("b", "ui-toolbar", { label: "Actions", items: [], overflowLabel: "More" }))).toEqual([]);
    expect(accepts(el("c", "ui-split-button", { text: "Start", options: [] }))).toEqual([]);
    expect(accepts(el("d", "ui-picker", { label: "Branch", options: [], filter: true, width: 20 }))).toEqual([]);
    expect(accepts(el("e", "ui-segmented", { label: "View", options: [], collapse: true }))).toEqual([]);
    expect(accepts(el("f", "ui-tabs", { label: "Tabs", collapse: true }))).toEqual([]);
    expect(accepts(el("g", "ui-tabs", { label: "Tabs", look: "browser", addLabel: "New tab" }))).toEqual([]);
  });
  it("refuses a prop the tag does not have", () => {
    expect(accepts(el("a", "ui-breadcrumb", { nope: 1 }))).not.toEqual([]);
  });
});
