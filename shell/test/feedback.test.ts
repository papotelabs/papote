// The feedback components' records as the tree checks them: the props and events each takes, and an
// unknown prop refused.

import { describe, expect, it } from "vitest";
import { ViewTree } from "../src/plugins/tree";

const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: unknown[] = [], events: string[] = []) => ({
  id, kind: "element", tag, props, events, children,
});
const insert = (node: unknown) => ({ op: "insert", parent: "~", index: 0, node });

describe("the feedback components in a view's tree", () => {
  it("accepts each with its props, its children and the events it listens to", () => {
    const tree = new ViewTree();
    for (const node of [
      el("c", "ui-callout", { tone: "warning", title: "Heads up", dismissible: true, details: "more", detailsOpen: false }, [el("b", "ui-button", {}, [])], ["dismiss", "toggle"]),
      el("k", "ui-confirm", { open: true, title: "Delete?", tone: "danger", busy: false }, [], ["confirm", "close"]),
      el("f", "ui-form-dialog", { open: true, title: "New", error: "Taken", submitLabel: "Create", submitDisabled: true }, [el("t", "ui-text-field", { label: "Name" })], ["submit", "close"]),
      el("d", "ui-disclosure", { label: "More", open: true, icon: "folder", detail: "3" }, [], ["toggle"]),
    ]) expect(tree.apply([insert(node)])).toEqual([]);
    expect(tree.listens("c", "dismiss")).toBe(true);
    expect(tree.listens("d", "toggle")).toBe(true);
  });

  it("refuses a prop a component does not have", () => {
    const tree = new ViewTree();
    expect(tree.apply([insert(el("c", "ui-callout", { color: "red" }))])[0]).toMatchObject({ code: "bad-prop" });
    expect(tree.apply([insert(el("d", "ui-disclosure", { label: "x", expanded: true }))])[0]).toMatchObject({ code: "bad-prop" });
  });

  it("no longer knows the error state, which a failure's toast and \"not loaded\" place replaced", () => {
    expect(new ViewTree().apply([insert(el("e", "ui-error-state", { title: "Could not read" }))])).not.toEqual([]);
  });
});
