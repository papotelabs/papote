// The looks Git's branch switcher needed, generic for any view: `ui-panel`'s `tone` (a notice box),
// `ui-listbox`'s `mono`, `check` and `groups` with an option's `trailing` and `group`, and
// `ui-text-field`'s `search` and `keyHint` with Escape emptying a filter before its popover closes.

import { describe, expect, it } from "vitest";
import { MAX_KEY_HINT, MAX_LISTBOX_GROUPS, choiceOptionsOf, choiceToggleOf, keyHintOf, listboxGroupsOf } from "../src/plugins/components";
import { ViewTree } from "../src/plugins/tree";
import { panelLook } from "../src/ui/lib/displayLook";
import { FIELD_BARE, FIELD_BOX, FIELD_KEY_HINT } from "../src/ui/lib/fieldLook";
import { LEAD_COLUMN, ITEM_LABEL_MONO, ITEM_TOGGLE, ITEM_TRAILING, GROUP_TRAILING, listboxRuns } from "../src/ui/lib/listboxLook";
import { fieldTakesEscape } from "../src/ui/lib/suggestionKeys";

const classes = (s: string) => s.split(/\s+/);
const el = (id: string, tag: string, props: Record<string, unknown> = {}) => ({ id, kind: "element", tag, props, events: [], children: [] });
const insert = (node: unknown) => ({ op: "insert", parent: "~", index: 0, node });

describe("ui-panel's tone", () => {
  it("fills a danger panel red and a warning one amber, bordered and padded, its links in its colour", () => {
    const danger = classes(panelLook({ tone: "danger" }));
    expect(danger).toEqual(expect.arrayContaining(["border-bad-border", "bg-bad-bg", "text-bad-text", "px-3", "py-2", "gap-1", "flex-none", "[&_.ui-link]:text-current"]));
    expect(danger).not.toContain("bg-surface");
    expect(danger).not.toContain("flex-1");
    expect(classes(panelLook({ tone: "warning" }))).toEqual(expect.arrayContaining(["border-pending-border", "bg-pending-bg", "text-pending-text"]));
    expect(classes(panelLook({ tone: "success" }))).toEqual(expect.arrayContaining(["bg-ok-bg", "text-ok-text"]));
    expect(classes(panelLook({ tone: "primary" }))).toEqual(expect.arrayContaining(["border-accent-line", "bg-accent-soft"]));
  });

  it("keeps the framed surface without a tone or with neutral, and drops missing on a toned one", () => {
    expect(panelLook({})).toBe(panelLook({ tone: "neutral" }));
    expect(classes(panelLook({}))).toEqual(expect.arrayContaining(["bg-surface", "flex-1"]));
    expect(classes(panelLook({ missing: true }))).toContain("border-dashed");
    expect(classes(panelLook({ tone: "danger", missing: true }))).not.toContain("border-dashed");
  });

  it("is accepted by the tree", () => {
    const tree = new ViewTree();
    expect(tree.apply([insert(el("p", "ui-panel", { tone: "danger" }))])).toEqual([]);
  });
});

describe("ui-listbox's options and groups", () => {
  it("reads an option's trailing text and group, and drops empty ones", () => {
    const [a, b] = choiceOptionsOf([
      { value: "main", label: "main", trailing: "↑3 ↓1", group: "local" },
      { value: "x", trailing: "", group: 3 },
    ]);
    expect(a).toMatchObject({ trailing: "↑3 ↓1", group: "local" });
    expect(b).toMatchObject({ trailing: undefined, group: undefined, toggle: undefined });
  });

  it("reads an option's toggle, a star by default, and none without a label", () => {
    const [a, b, c] = choiceOptionsOf([
      { value: "main", toggle: { label: "Star main", pressed: true } },
      { value: "x", toggle: { label: "Pin x", icon: "pin" } },
      { value: "y", toggle: { pressed: true } },
    ]);
    expect(a?.toggle).toEqual({ label: "Star main", pressed: true, icon: "star" });
    expect(b?.toggle).toEqual({ label: "Pin x", pressed: false, icon: "pin" });
    expect(c?.toggle).toBeUndefined();
    expect(choiceToggleOf("star")).toBeUndefined();
  });

  it("hides the toggle until hover or focus, and keeps a pressed one shown and filled", () => {
    expect(classes(ITEM_TOGGLE)).toEqual(expect.arrayContaining([
      "opacity-0", "group-hover:opacity-100", "group-focus-within:opacity-100", "pointer-coarse:opacity-100", "aria-pressed:opacity-100", "aria-pressed:[&_svg]:fill-current",
    ]));
  });

  it("reads the groups, leaving out malformed and repeated ones, up to the cap", () => {
    expect(listboxGroupsOf([
      { key: "local", label: "Local branches", trailing: "5" },
      { key: "local", label: "Again" },
      { key: "remote" },
      "remote",
      { key: "remote", label: "Remote branches", trailing: "" },
    ])).toEqual([
      { key: "local", label: "Local branches", trailing: "5" },
      { key: "remote", label: "Remote branches", trailing: undefined },
    ]);
    expect(listboxGroupsOf("local")).toEqual([]);
    const many = Array.from({ length: MAX_LISTBOX_GROUPS + 5 }, (_, i) => ({ key: `g${i}`, label: `G${i}` }));
    expect(listboxGroupsOf(many)).toHaveLength(MAX_LISTBOX_GROUPS);
  });

  it("cuts the options into runs of one group, each under its heading", () => {
    const local = { key: "local", label: "Local branches", trailing: "2" };
    const remote = { key: "remote", label: "Remote branches" };
    expect(listboxRuns(["local", "local", "remote"], [local, remote])).toEqual([
      { heading: local, start: 0, end: 2 },
      { heading: remote, start: 2, end: 3 },
    ]);
  });

  it("lists a run without a heading when its group has none, and everything in one run without headings", () => {
    const local = { key: "local", label: "Local" };
    expect(listboxRuns([undefined, "local", "other", "local"], [local])).toEqual([
      { heading: undefined, start: 0, end: 1 },
      { heading: local, start: 1, end: 2 },
      { heading: undefined, start: 2, end: 3 },
      { heading: local, start: 3, end: 4 },
    ]);
    expect(listboxRuns(["a", "b"], [])).toEqual([{ heading: undefined, start: 0, end: 2 }]);
    expect(listboxRuns([], [local])).toEqual([]);
  });

  it("draws the mono label, the leading column, the trailing text and the heading's count plainly", () => {
    expect(classes(ITEM_LABEL_MONO)).toEqual(expect.arrayContaining(["font-mono", "text-xs", "font-semibold"]));
    expect(classes(LEAD_COLUMN)).toEqual(expect.arrayContaining(["inline-[1rem]", "flex-none", "[&_.ui-icon]:text-muted"]));
    expect(classes(ITEM_TRAILING)).toEqual(expect.arrayContaining(["text-muted", "whitespace-nowrap", "tabular-nums"]));
    expect(classes(GROUP_TRAILING)).toEqual(expect.arrayContaining(["ms-auto", "normal-case"]));
  });

  it("is accepted by the tree with its new props", () => {
    const tree = new ViewTree();
    const list = el("l", "ui-listbox", { label: "Branches", options: [], mono: true, check: "start", groups: [] });
    expect(tree.apply([insert(list)])).toEqual([]);
  });
});

describe("ui-text-field's search look", () => {
  it("reads a short key hint, and none past the cap or empty", () => {
    expect(keyHintOf("Esc")).toBe("Esc");
    expect(keyHintOf("")).toBeUndefined();
    expect(keyHintOf(3)).toBeUndefined();
    expect(keyHintOf("x".repeat(MAX_KEY_HINT + 1))).toBeUndefined();
  });

  it("gives the box the field's border and ring, the input none, the hint the key look", () => {
    expect(classes(FIELD_BOX)).toEqual(expect.arrayContaining(["border-border-strong", "focus-within:border-accent", "has-[input:focus-visible]:outline-accent"]));
    expect(classes(FIELD_BARE)).toEqual(expect.arrayContaining(["border-0", "bg-transparent", "focus-visible:outline-none", "max-regular:text-[16px]", "text-ellipsis", "placeholder:text-ellipsis"]));
    expect(classes(FIELD_KEY_HINT)).toContain("font-mono");
  });

  it("takes Escape while a filter has text or its suggestions are open, and leaves it to the overlay otherwise", () => {
    expect(fieldTakesEscape({ suggestions: false, search: true, value: "ma" })).toBe(true);
    expect(fieldTakesEscape({ suggestions: false, search: true, value: "" })).toBe(false);
    expect(fieldTakesEscape({ suggestions: false, search: false, value: "ma" })).toBe(false);
    expect(fieldTakesEscape({ suggestions: true, search: false, value: "" })).toBe(true);
  });

  it("is accepted by the tree with search and keyHint", () => {
    const tree = new ViewTree();
    expect(tree.apply([insert(el("f", "ui-text-field", { label: "Filter branches", labelHidden: true, search: true, keyHint: "Esc" }))])).toEqual([]);
  });
});
