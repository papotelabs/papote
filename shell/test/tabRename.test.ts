// What the Terminal plugin's tabs needed of `ui-tabs` and `ui-text-field`: the inline rename's end
// (renameEnd.ts), the keys its field keeps, `maxLength`, the names of a tab's ⋯ and ✕
// (tabStrings.ts), the tree taking the new props and events, and long labels and dialog titles
// cut or wrapped rather than widening their box.

import { describe, expect, it } from "vitest";
import { maxLengthOf } from "../src/plugins/components";
import { ViewTree } from "../src/plugins/tree";
import { fieldKeepsKey, renameEnd } from "../src/ui/lib/renameEnd";
import { tabText } from "../src/ui/lib/tabStrings";
import tabsSource from "../src/ui/lib/Tabs.tsx?raw";
import dialogSource from "../src/ui/lib/Dialog.tsx?raw";

const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: unknown[] = [], events: string[] = []) => ({
  id, kind: "element", tag, props, events, children,
});
const key = (k: string, mods: Partial<Record<"ctrlKey" | "altKey" | "metaKey", boolean>> = {}) => ({ key: k, ctrlKey: false, altKey: false, metaKey: false, ...mods });

describe("the end of an inline rename", () => {
  it("commits the typed name, trimmed", () => {
    expect(renameEnd("  build server ", "cmd")).toEqual({ kind: "commit", value: "build server" });
  });

  it("is a cancel when the name is empty, blank or unchanged", () => {
    expect(renameEnd("", "cmd")).toEqual({ kind: "cancel" });
    expect(renameEnd("   ", "cmd")).toEqual({ kind: "cancel" });
    expect(renameEnd(" cmd ", "cmd")).toEqual({ kind: "cancel" });
  });
});

describe("the keys the rename field keeps", () => {
  it("keeps typing and editing keys, Enter and Escape", () => {
    for (const k of ["a", "Delete", "Backspace", "ArrowLeft", "Home", "End", "Enter", "Escape", " "]) expect(fieldKeepsKey(key(k))).toBe(true);
  });

  it("lets the app's shortcuts and the function keys through", () => {
    expect(fieldKeepsKey(key("k", { ctrlKey: true }))).toBe(false);
    expect(fieldKeepsKey(key("ArrowLeft", { altKey: true }))).toBe(false);
    expect(fieldKeepsKey(key(",", { metaKey: true }))).toBe(false);
    expect(fieldKeepsKey(key("F2"))).toBe(false);
    expect(fieldKeepsKey(key("F10"))).toBe(false);
  });
});

describe("maxLength", () => {
  it("is a whole number from 1 to 10,000; anything else is none", () => {
    expect(maxLengthOf(64)).toBe(64);
    expect(maxLengthOf(1)).toBe(1);
    expect(maxLengthOf(10_000)).toBe(10_000);
    for (const bad of [0, -3, 2.5, 10_001, "64", null, undefined, Number.NaN]) expect(maxLengthOf(bad)).toBeUndefined();
  });
});

describe("a tab's ⋯ and ✕", () => {
  it("are named after the tab", () => {
    expect(tabText("more", { label: "PowerShell" })).toBe("More actions for PowerShell");
    expect(tabText("close", { label: "PowerShell" })).toBe("Close PowerShell");
    expect(tabText("rename", { label: "PowerShell" })).toBe("Rename PowerShell");
  });

  it("carry those names in the strip", () => {
    expect(tabsSource).toContain('aria-label={tabText("close", { label: tab.label })}');
    expect(tabsSource).toContain('aria-label={tabText("more", { label: tab.label })}');
    expect(tabsSource).toContain('data-action="tab-menu"');
  });
});

describe("the tree", () => {
  it("takes a tab's editing and maxLength, and the strip's activate, rename and renamecancel", () => {
    const tree = new ViewTree();
    const tab = el("t1", "ui-tab", { key: "a", label: "cmd", menu: "terminal.tab", editing: true, maxLength: 64 });
    const strip = el("tabs", "ui-tabs", { label: "Sessions" }, [tab], ["select", "activate", "rename", "renamecancel"]);
    expect(tree.apply([{ op: "insert", parent: "~", index: 0, node: strip }])).toEqual([]);
    expect(tree.listens("tabs", "activate")).toBe(true);
    expect(tree.listens("tabs", "rename")).toBe(true);
    expect(tree.listens("tabs", "renamecancel")).toBe(true);
    const drawn = tree.nodes.t1;
    expect(drawn?.kind === "element" ? drawn.props : {}).toMatchObject({ editing: true, maxLength: 64 });
  });

  it("takes a text field's autoFocus and maxLength", () => {
    const tree = new ViewTree();
    const field = el("f", "ui-text-field", { label: "Name", autoFocus: true, maxLength: 64 }, [], ["input", "submit"]);
    expect(tree.apply([{ op: "insert", parent: "~", index: 0, node: field }])).toEqual([]);
  });
});

describe("long labels and titles", () => {
  it("cut a tab's label with an ellipsis at 16rem", () => {
    expect(tabsSource).toMatch(/TAB_LABEL = "ui-tab-label min-inline-0 max-inline-\[16rem\] overflow-hidden text-ellipsis"/);
  });

  it("wrap a dialog's title anywhere rather than widening the dialog", () => {
    expect(dialogSource).toMatch(/<h2 class="[^"]*min-inline-0[^"]*\[overflow-wrap:anywhere\]/);
  });
});
