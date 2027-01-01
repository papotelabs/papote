// The forms family: the readers of a view's props (ui/lib/formModel.ts), the tree's checks of its
// records against the contract, and the icon catalogue's common names, which the shell draws at once.

import { describe, expect, it } from "vitest";
import { COMMON_ICONS } from "@papote/plugin";
import { ViewTree } from "../src/plugins/tree";
import {
  addTags, boundsOf, cutCodePoints, chipText, comboOptionsOf, iconLabelsOf, iconListOf, iconName, iconsWithChosen, kvEntriesOf, matchOptions, maxTagsOf, moveThumb, notesOf,
  numberText, parseNumber, rangeOf, shareOf, snapTo, textListOf, toggled, trackOf,
} from "../src/ui/lib/formModel";
import { iconFor } from "../src/ui/lib/Icon";

const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: unknown[] = [], events: string[] = []) => ({
  id, kind: "element", tag, props, events, children,
});
const insert = (parent: string, index: number, node: unknown) => ({ op: "insert", parent, index, node });

describe("a slider's track", () => {
  it("takes 0 to 100 by 1 when the props are absent or bad", () => {
    expect(trackOf({})).toEqual({ min: 0, max: 100, step: 1 });
    expect(trackOf({ min: "x", max: Number.NaN, step: 0 })).toEqual({ min: 0, max: 100, step: 1 });
    expect(trackOf({ min: 10, max: 5 })).toEqual({ min: 10, max: 10, step: 1 });
  });

  it("snaps a value to the steps and keeps it within the track", () => {
    const t = trackOf({ min: 0, max: 1, step: 0.1 });
    expect(snapTo(0.30000000000000004, t)).toBe(0.3);
    expect(snapTo(7, t)).toBe(1);
    expect(snapTo(-3, t)).toBe(0);
    expect(snapTo("5", t)).toBe(0);
    expect(snapTo(undefined, trackOf({ min: 20, max: 80 }))).toBe(20);
    expect(snapTo(55, trackOf({ min: 0, max: 100, step: 10 }))).toBe(60);
  });

  it("gives the share of a value along the track", () => {
    expect(shareOf(25, trackOf({}))).toBe(0.25);
    expect(shareOf(5, trackOf({ min: 3, max: 3 }))).toBe(0);
    expect(shareOf(500, trackOf({}))).toBe(1);
  });
});

describe("a range", () => {
  const t = trackOf({ min: 0, max: 10 });

  it("keeps low under high, and high at the track's end when absent", () => {
    expect(rangeOf(2, 8, t)).toEqual({ low: 2, high: 8 });
    expect(rangeOf(9, 3, t)).toEqual({ low: 3, high: 9 });
    expect(rangeOf(4, undefined, t)).toEqual({ low: 4, high: 10 });
  });

  it("stops a thumb at the other", () => {
    expect(moveThumb({ low: 2, high: 8 }, "low", 9, t)).toEqual({ low: 8, high: 8 });
    expect(moveThumb({ low: 2, high: 8 }, "high", 1, t)).toEqual({ low: 2, high: 2 });
    expect(moveThumb({ low: 2, high: 8 }, "high", 6, t)).toEqual({ low: 2, high: 6 });
  });
});

describe("a number field", () => {
  it("reads only the finite bounds, and a step above 0", () => {
    expect(boundsOf({ min: 1, max: "9", step: 0 })).toEqual({ min: 1 });
    expect(boundsOf({ min: -2, max: 5, step: 0.5 })).toEqual({ min: -2, max: 5, step: 0.5 });
  });

  it("parses what was typed, within the bounds, null when empty or not a number", () => {
    expect(parseNumber(" 12 ", {})).toBe(12);
    expect(parseNumber("3,5", {})).toBe(3.5);
    expect(parseNumber("500", { max: 100 })).toBe(100);
    expect(parseNumber("-5", { min: 0 })).toBe(0);
    expect(parseNumber("", {})).toBeNull();
    expect(parseNumber("abc", {})).toBeNull();
    expect(parseNumber("Infinity", {})).toBeNull();
  });

  it("reads commas between groups of three as thousands where the locale's decimal mark is a point", () => {
    expect(parseNumber("1,000", {}, "en")).toBe(1000);
    expect(parseNumber("-12,345.5", {}, "en")).toBe(-12345.5);
    expect(parseNumber("1,5", {}, "en")).toBe(1.5);
    // Where the comma is the decimal mark, it stays one.
    expect(parseNumber("1,000", {}, "fr")).toBe(1);
    expect(parseNumber("1.234", {}, "de")).toBe(1.234);
    // Two marks that are no grouping are no number.
    expect(parseNumber("1,2.3", {}, "en")).toBeNull();
    expect(parseNumber("1,000,0", {}, "en")).toBeNull();
  });

  it("shows a number's text, and nothing for anything else", () => {
    expect(numberText(8080)).toBe("8080");
    expect(numberText(null)).toBe("");
    expect(numberText("8")).toBe("");
  });
});

describe("tags", () => {
  it("adds what was typed, split at commas and new lines, trimmed, without empties or repeats", () => {
    expect(addTags(["a"], " b , a,,c\nd ", 10)).toEqual(["a", "b", "c", "d"]);
  });

  it("stops at the most and cuts a tag at its length", () => {
    expect(addTags(["a"], "b,c,d", 3)).toEqual(["a", "b", "c"]);
    expect(addTags([], "abcdef", 5, 3)).toEqual(["abc"]);
  });

  it("counts a tag's length in characters, as the server does, not in UTF-16 units", () => {
    expect(addTags([], "😀😀😀😀", 5, 3)).toEqual(["😀😀😀"]);
    expect(cutCodePoints("ab", 5)).toBe("ab");
    expect(cutCodePoints("a😀b", 2)).toBe("a😀");
  });

  it("reads a list of texts, leaving out the rest, and the most as 1 to 200", () => {
    expect(textListOf(["a", 1, null, "b"])).toEqual(["a", "b"]);
    expect(textListOf("a")).toEqual([]);
    expect(textListOf(Array.from({ length: 300 }, () => "x"))).toHaveLength(200);
    expect(maxTagsOf(5)).toBe(5);
    expect(maxTagsOf(0)).toBe(200);
    expect(maxTagsOf(9999)).toBe(200);
    expect(maxTagsOf("5")).toBe(200);
  });
});

describe("the key-value rows", () => {
  it("keeps the objects, with a text name and value each, and drops the rest", () => {
    expect(kvEntriesOf([{ name: "A", value: "1" }, { name: 3 }, null, "x", { value: "v" }])).toEqual([
      { name: "A", value: "1" },
      { name: "", value: "" },
      { name: "", value: "v" },
    ]);
    expect(kvEntriesOf({ A: "1" })).toEqual([]);
  });

  it("reads at most 200 rows", () => {
    expect(kvEntriesOf(Array.from({ length: 250 }, () => ({ name: "n", value: "v" })))).toHaveLength(200);
  });
});

describe("a combobox's options", () => {
  const options = comboOptionsOf([{ value: "src" }, { value: "docs/api", label: "API", detail: "3 pages" }, { label: "no value" }, 5]);

  it("labels an option by its value when it has no label, and leaves out what has no value", () => {
    expect(options).toEqual([
      { value: "src", label: "src", detail: undefined, icon: undefined },
      { value: "docs/api", label: "API", detail: "3 pages", icon: undefined },
    ]);
  });

  it("narrows by the text, ignoring case, in the label or the value; a blank text keeps all", () => {
    expect(matchOptions(options, "api").map((o) => o.value)).toEqual(["docs/api"]);
    expect(matchOptions(options, "DOCS").map((o) => o.value)).toEqual(["docs/api"]);
    expect(matchOptions(options, "  ")).toHaveLength(2);
    expect(matchOptions(options, "zzz")).toEqual([]);
  });
});

describe("a multi-picker", () => {
  const options = [{ value: "a" }, { value: "b" }, { value: "c" }];

  it("toggles a value, keeping the options' order and dropping values no option has", () => {
    expect(toggled(options, ["c"], "a")).toEqual(["a", "c"]);
    expect(toggled(options, ["a", "c"], "a")).toEqual(["c"]);
    expect(toggled(options, ["gone", "b"], "c")).toEqual(["b", "c"]);
  });

  it("says what is chosen on the chip: the placeholder, the labels when few, else a count", () => {
    const count = (n: number) => `${String(n)} chosen`;
    expect(chipText([], undefined, "Pick", count)).toBe("Pick");
    expect(chipText(["web", "db"], undefined, "Pick", count)).toBe("web, db");
    expect(chipText(["a", "b", "c"], undefined, "Pick", count)).toBe("3 chosen");
    expect(chipText(["a", "b", "c"], "{count} services", "Pick", count)).toBe("3 services");
  });
});

describe("an icon picker", () => {
  it("offers the whole catalogue when icons are absent, and only well-formed names otherwise", () => {
    expect(iconListOf(undefined)).toBeUndefined();
    expect(iconListOf(["bot", "Bad Name", "bot", 4, "git-branch"])).toEqual(["bot", "git-branch"]);
  });

  it("keeps a chosen icon the list does not offer", () => {
    expect(iconsWithChosen(["bot", "bell"], "star")).toEqual(["star", "bot", "bell"]);
    expect(iconsWithChosen(["bot", "bell"], "bell")).toEqual(["bot", "bell"]);
    expect(iconsWithChosen(["bot"], "")).toEqual(["bot"]);
  });

  it("names an icon by its label, else by its name with spaces; a label named toString is no method", () => {
    const labels = iconLabelsOf({ bot: "Robot", n: 3 });
    expect(iconName("bot", labels)).toBe("Robot");
    expect(iconName("git-branch", labels)).toBe("git branch");
    expect(iconName("toString", labels)).toBe("toString");
  });

  it("draws the catalogue's common icons at once (the rest: lucideLibrary.test.ts)", () => {
    const placeholder = iconFor("no-such-icon");
    for (const name of COMMON_ICONS) expect(iconFor(name), name).not.toBe(placeholder);
  });
});

describe("the notes under a field", () => {
  it("keeps a non-empty hint and error, and nothing else", () => {
    expect(notesOf({ hint: "Letters only", error: "" })).toEqual({ hint: "Letters only" });
    expect(notesOf({ hint: 3, error: "Taken" })).toEqual({ error: "Taken" });
    expect(notesOf({})).toEqual({});
  });
});

describe("the tree", () => {
  it("accepts the forms components, and a hint and an error on a field", () => {
    const tree = new ViewTree();
    const refused = tree.apply([
      insert("~", 0, el("s", "ui-slider", { label: "Volume", value: 4, max: 10, valueText: "4" }, [], ["input", "change"])),
      insert("~", 1, el("r", "ui-range-slider", { label: "Fade", low: 1, high: 3 }, [], ["change"])),
      insert("~", 2, el("n", "ui-number-field", { label: "Port", value: null, unit: "tcp" }, [], ["change"])),
      insert("~", 3, el("c", "ui-combobox", { label: "Folder", value: "a", options: [{ value: "a" }] }, [], ["input", "change", "submit"])),
      insert("~", 4, el("m", "ui-multi-picker", { label: "Services", value: ["a"], options: [{ value: "a", label: "a" }] }, [], ["change"])),
      insert("~", 5, el("t", "ui-tag-input", { label: "Tags", value: ["a"] }, [], ["change"])),
      insert("~", 6, el("k", "ui-kv-editor", { label: "Env", entries: [{ name: "A", value: "1" }] }, [], ["change"])),
      insert("~", 7, el("i", "ui-icon-picker", { label: "Icon", value: "bot" }, [], ["change"])),
      insert("~", 8, el("f", "ui-text-field", { label: "Name", hint: "Short", error: "Taken" }, [], ["input"])),
      insert("~", 9, el("x", "ui-text", { truncate: true }, [])),
    ]);
    expect(refused).toEqual([]);
    expect(tree.listens("s", "input")).toBe(true);
  });

  it("refuses unknown props and children on them", () => {
    const tree = new ViewTree();
    const refused = tree.apply([
      insert("~", 0, el("s", "ui-slider", { label: "x", orientation: "vertical" })),
      insert("~", 1, el("k", "ui-kv-editor", { label: "x" }, [el("b", "ui-button")])),
      insert("~", 2, el("t", "ui-tag-input", { label: "x", style: "x" })),
    ]);
    expect(refused).toHaveLength(3);
  });
});
