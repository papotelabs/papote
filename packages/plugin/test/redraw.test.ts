import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { MutationRecord } from "../src/protocol";
import { el } from "../src/view/index";
import { LiveProp, LiveText, Region, refill } from "../src/view/redraw";

beforeEach(() => {
  vi.stubGlobal("postMessage", () => undefined);
  vi.stubGlobal("addEventListener", () => undefined);
});
afterEach(() => {
  vi.unstubAllGlobals();
});

const ops = (records: MutationRecord[]) => records.map((r) => r.op);

describe("live text and prop", () => {
  it("send a record only when the value changes", () => {
    const t = new LiveText("a");
    expect(t.set("a")).toEqual([]);
    expect(ops(t.set("b"))).toEqual(["text"]);
    expect(t.set("b")).toEqual([]);
    const node = el("ui-text", { size: "small" });
    const p = new LiveProp(node, "size");
    expect(p.set("small")).toEqual([]);
    expect(ops(p.set(null))).toEqual(["prop"]);
    expect(p.set(null)).toEqual([]);
  });
});

describe("region", () => {
  it("fills, replaces and empties", () => {
    const r = new Region();
    expect(ops(r.fill(el("ui-text")))).toEqual(["insert"]);
    expect(ops(r.fill("hello"))).toEqual(["remove", "insert"]);
    expect(ops(r.fill(null))).toEqual(["remove"]);
    expect(r.fill(null)).toEqual([]);
  });

  it("shows again only when the key changes", () => {
    const r = new Region();
    const build = vi.fn(() => el("ui-text"));
    expect(ops(r.show(["a", 1], build))).toEqual(["insert"]);
    expect(r.show(["a", 1], build)).toEqual([]);
    expect(build).toHaveBeenCalledTimes(1);
    expect(ops(r.show(["a", 2], build))).toEqual(["remove", "insert"]);
    r.rekey(["a", 3]);
    expect(r.show(["a", 3], build)).toEqual([]);
  });

  it("updates a drawn part in place while its key stays", () => {
    const r = new Region();
    const build = () => {
      const live = new LiveText("");
      return { node: el("ui-text", {}, [live.node]), update: (state: string) => live.set(state) };
    };
    expect(ops(r.showDrawn(["k"], build, "one"))).toEqual(["insert", "text"]);
    expect(ops(r.showDrawn(["k"], build, "two"))).toEqual(["text"]);
    expect(r.showDrawn(["k"], build, "two")).toEqual([]);
    expect(ops(r.showDrawn(["other"], build, "two"))).toEqual(["remove", "insert", "text"]);
  });
});

describe("refill", () => {
  it("removes the children from the last and inserts the new ones", () => {
    const parent = el("ui-stack");
    const records = refill(parent, 2, [el("ui-text"), "x"]);
    expect(ops(records)).toEqual(["remove", "remove", "insert", "insert"]);
  });
});
