// The right-click menus' data: how entries are tidied, which edit items are greyed, and how the
// selection's Copy joins the menu found (ui/lib/contextMenu.ts, textMenu.ts, menuResolve.ts).

import { describe, expect, it } from "vitest";
import { SEPARATOR, tidy, type MenuAction, type MenuEntry } from "../src/ui/lib/contextMenu";
import { noSelectionCopy, withSelection } from "../src/ui/lib/menuResolve";
import { editEntries, type EditFacts, type EditOps } from "../src/ui/lib/textMenu";

const noop = () => undefined;
const act = (id: string): MenuAction => ({ id, label: id, run: noop });
const ids = (entries: readonly MenuEntry[]) => entries.map((e) => (e === SEPARATOR ? "|" : e.id));
const ops: EditOps = { undo: noop, redo: noop, cut: noop, copy: noop, paste: noop, selectAll: noop };
const greyed = (f: EditFacts) =>
  editEntries(f, ops, false)
    .filter((e): e is MenuAction => e !== SEPARATOR && !("items" in e))
    .filter((e) => e.disabled === true)
    .map((e) => e.id);
const field: EditFacts = { readOnly: false, hasSelection: true, secret: false, empty: false };

describe("tidy", () => {
  it("drops separators at the ends and twice in a row", () => {
    expect(ids(tidy([SEPARATOR, act("a"), SEPARATOR, SEPARATOR, act("b"), SEPARATOR]))).toEqual(["a", "|", "b"]);
  });
  it("drops an empty submenu, and one left empty once tidied", () => {
    expect(ids(tidy([act("a"), { id: "s", label: "s", items: [] }, { id: "t", label: "t", items: [SEPARATOR] }]))).toEqual(["a"]);
  });
  it("tidies inside submenus", () => {
    const [sub] = tidy([{ id: "s", label: "s", items: [SEPARATOR, act("x"), SEPARATOR] }]);
    expect(sub !== undefined && sub !== SEPARATOR && "items" in sub ? ids(sub.items) : null).toEqual(["x"]);
  });
  it("answers nothing for nothing", () => {
    expect(tidy([SEPARATOR, SEPARATOR])).toEqual([]);
  });
});

describe("editEntries", () => {
  it("reads Undo, Redo | Cut, Copy, Paste | Select all", () => {
    expect(ids(editEntries(field, ops, false))).toEqual(["edit.undo", "edit.redo", "|", "edit.cut", "edit.copy", "edit.paste", "|", "edit.selectAll"]);
  });
  it("greys nothing in a writable field with a selection", () => {
    expect(greyed(field)).toEqual([]);
  });
  it("greys Cut and Copy without a selection", () => {
    expect(greyed({ ...field, hasSelection: false })).toEqual(["edit.cut", "edit.copy"]);
  });
  it("leaves Copy and Select all in a read-only field", () => {
    expect(greyed({ ...field, readOnly: true })).toEqual(["edit.undo", "edit.redo", "edit.cut", "edit.paste"]);
  });
  it("copies nothing out of a password", () => {
    expect(greyed({ ...field, secret: true })).toEqual(["edit.cut", "edit.copy"]);
  });
  it("greys Select all in an empty field, and Undo and Redo the history says are empty", () => {
    expect(greyed({ ...field, hasSelection: false, empty: true, canUndo: false, canRedo: false })).toEqual(["edit.undo", "edit.redo", "edit.cut", "edit.copy", "edit.selectAll"]);
  });
  it("shows the OS's keys", () => {
    const keys = (mac: boolean) => editEntries(field, ops, mac).flatMap((e) => (e !== SEPARATOR && !("items" in e) && e.id === "edit.redo" ? [e.keys] : []));
    expect(keys(false)).toEqual(["Ctrl Y"]);
    expect(keys(true)).toEqual(["⌘ ⇧ Z"]);
  });
});

describe("withSelection", () => {
  it("puts the selection's group first, a line before the menu found", () => {
    expect(ids(withSelection([act("text.copy")], [act("open"), SEPARATOR, act("delete")]))).toEqual(["text.copy", "|", "open", "|", "delete"]);
  });
  it("is the selection's group alone when nothing else answered", () => {
    expect(ids(withSelection([act("text.copy")], null))).toEqual(["text.copy"]);
  });
});

describe("noSelectionCopy", () => {
  const within = (marked: boolean): Pick<Element, "closest"> => ({
    closest: (selector: string) => (marked && selector === "[data-no-selection-copy]" ? ({} as Element) : null),
  } as Pick<Element, "closest">);
  it("is true under an element marked data-no-selection-copy", () => {
    expect(noSelectionCopy(within(true))).toBe(true);
  });
  it("is false elsewhere", () => {
    expect(noSelectionCopy(within(false))).toBe(false);
  });
});
