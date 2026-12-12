import { createEffect, createRoot } from "solid-js";
import { describe, expect, it } from "vitest";
import { parseWorkerMessage } from "../src/plugins/protocol";
import { ViewTree } from "../src/plugins/tree";

const text = (id: string, data: string) => ({ id, kind: "text", data });
const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: unknown[] = [], events: string[] = []) => ({
  id, kind: "element", tag, props, events, children,
});
const insert = (parent: string, index: number, node: unknown) => ({ op: "insert", parent, index, node });

describe("ViewTree", () => {
  it("inserts a subtree flat, by id, under the root", () => {
    const tree = new ViewTree();
    const refused = tree.apply([insert("~", 0, el("s", "ui-stack", { gap: 2 }, [el("h", "ui-heading", {}, [text("t", "Dice")])]))]);
    expect(refused).toEqual([]);
    expect(tree.rootChildren).toEqual(["s"]);
    expect(tree.nodes.s).toMatchObject({ kind: "element", tag: "ui-stack", children: ["h"] });
    expect(tree.nodes.t).toEqual({ id: "t", kind: "text", data: "Dice" });
  });

  it("sets text and props in place, and null clears a prop", () => {
    const tree = new ViewTree();
    tree.apply([insert("~", 0, el("b", "ui-button", { tone: "primary" }, [text("bt", "Roll")], ["press"]))]);
    tree.apply([
      { op: "text", id: "bt", data: "Rolling…" },
      { op: "prop", id: "b", name: "disabled", value: true },
      { op: "prop", id: "b", name: "tone", value: null },
    ]);
    expect(tree.nodes.bt).toMatchObject({ data: "Rolling…" });
    expect(tree.nodes.b).toMatchObject({ props: { disabled: true } });
    const b = tree.nodes.b;
    expect(b?.kind === "element" && "tone" in b.props).toBe(false);
  });

  it("clears a prop in place: what reads another prop is not told", () => {
    const tree = new ViewTree();
    tree.apply([insert("~", 0, el("b", "ui-button", { tone: "primary", disabled: false }))]);
    const node = tree.nodes.b;
    const props = node?.kind === "element" ? node.props : null;
    let runs = 0;
    const dispose = createRoot((d) => {
      createEffect(() => {
        const b = tree.nodes.b;
        if (b?.kind === "element") expect(b.props.disabled).toBe(false);
        runs += 1;
      });
      return d;
    });
    expect(runs).toBe(1);
    tree.apply([{ op: "prop", id: "b", name: "tone", value: null }]);
    expect(runs).toBe(1);
    const after = tree.nodes.b;
    expect(after?.kind === "element" ? after.props : undefined).toBe(props);
    dispose();
  });

  it("removes a child and every node under it", () => {
    const tree = new ViewTree();
    tree.apply([
      insert("~", 0, el("a", "ui-text", {}, [text("at", "a")])),
      insert("~", 1, el("b", "ui-row", {}, [el("c", "ui-text", {}, [text("ct", "c")])])),
    ]);
    expect(tree.apply([{ op: "remove", parent: "~", index: 1 }])).toEqual([]);
    expect(tree.rootChildren).toEqual(["a"]);
    expect(tree.nodes.b).toBeUndefined();
    expect(tree.nodes.c).toBeUndefined();
    expect(tree.nodes.ct).toBeUndefined();
    // The ids are free again.
    expect(tree.apply([insert("~", 1, el("c", "ui-text"))])).toEqual([]);
  });

  it("refuses an unknown tag or prop, a taken id, a bad parent, and applies the rest", () => {
    const tree = new ViewTree();
    const refused = tree.apply([
      insert("~", 0, el("x", "ui-marquee")),
      insert("~", 0, el("y", "ui-text", { style: "color: red" })),
      insert("~", 0, el("ok", "ui-text")),
      insert("~", 0, el("ok", "ui-text")),
      insert("nope", 0, el("z", "ui-text")),
      insert("~", 9, el("far", "ui-text")),
      insert("~", 0, el("d", "ui-divider", {}, [text("dt", "no")])),
      { op: "prop", id: "ok", name: "onclick", value: "x" },
      { op: "text", id: "ok", data: "not a text node" },
      { op: "wiggle" },
    ]);
    expect(refused.map((r) => r.code)).toEqual([
      "bad-tag", "bad-prop", "bad-node", "bad-node", "bad-node", "bad-node", "bad-prop", "bad-node", "bad-record",
    ]);
    expect(tree.rootChildren).toEqual(["ok"]);
    // A refused subtree leaves none of its nodes behind.
    expect(tree.nodes.y).toBeUndefined();
    expect(tree.nodes.dt).toBeUndefined();
  });

  it("refuses a tag named like an Object property rather than throwing", () => {
    const tree = new ViewTree();
    const refused = tree.apply([insert("~", 0, el("c", "constructor")), insert("~", 0, el("p", "__proto__"))]);
    expect(refused.map((r) => r.code)).toEqual(["bad-tag", "bad-tag"]);
    expect(tree.rootChildren).toEqual([]);
  });

  it("keeps only the events a component can send", () => {
    const tree = new ViewTree();
    tree.apply([insert("~", 0, el("b", "ui-button", {}, [], ["press", "hover"]))]);
    expect(tree.listens("b", "press")).toBe(true);
    expect(tree.listens("b", "hover")).toBe(false);
    expect(tree.listens("missing", "press")).toBe(false);
  });

  it("owns a text field's value: shows input at once, drops a value for an older input", () => {
    const tree = new ViewTree();
    tree.apply([insert("~", 0, el("f", "ui-text-field", { label: "Search" }, [], ["input"]))]);
    expect(tree.input("f", "w")).toBe(1);
    expect(tree.input("f", "wi")).toBe(2);
    expect(tree.nodes.f).toMatchObject({ props: { value: "wi" } });
    // The worker answers input 1 late: dropped. Without a seq: dropped too, once the person typed.
    tree.apply([{ op: "prop", id: "f", name: "value", value: "W", seq: 1 }]);
    tree.apply([{ op: "prop", id: "f", name: "value", value: "" }]);
    expect(tree.nodes.f).toMatchObject({ props: { value: "wi" } });
    // For the latest input: applied (the worker clears the field after a submit).
    tree.apply([{ op: "prop", id: "f", name: "value", value: "", seq: 2 }]);
    expect(tree.nodes.f).toMatchObject({ props: { value: "" } });
  });
});

describe("parseWorkerMessage", () => {
  it("reads the contract's messages and ignores the rest", () => {
    expect(parseWorkerMessage({ t: "pong" })).toEqual({ t: "pong" });
    expect(parseWorkerMessage({ t: "call", id: 3, handler: "roll" })).toEqual({ t: "call", id: 3, handler: "roll", args: {} });
    expect(parseWorkerMessage({ t: "call", id: "3", handler: "roll" })).toBeNull();
    expect(parseWorkerMessage({ t: "call", id: 3, handler: "roll", args: [1] })).toBeNull();
    expect(parseWorkerMessage({ t: "mutations", records: [] })).toEqual({ t: "mutations", records: [] });
    expect(parseWorkerMessage({ t: "error", message: "boom" })).toEqual({ t: "error", code: "exception", message: "boom" });
    expect(parseWorkerMessage({ t: "eval", code: "…" })).toBeNull();
    expect(parseWorkerMessage("pong")).toBeNull();
  });
});
