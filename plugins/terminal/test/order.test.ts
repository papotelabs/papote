// The strip's order model (views/order.ts) and the strip's choice of which tabs to draw anew.

import { describe, expect, it } from "vitest";
import { afterMove, arrange, layoutOrder, moveTo, placeAfter, sameOrder, settle, step } from "../views/order.ts";
import { steady } from "../views/strip.ts";

const s = (id: string) => ({ id });
const ids = (list: { id: string }[]) => list.map((x) => x.id);

describe("the order of the strip", () => {
  it("reads the layout's session ids in order, skipping malformed and repeated tabs", () => {
    expect(layoutOrder({ tabs: [{ session: "t_3" }, { session: "" }, null, { session: "t_1" }, { session: "t_3" }, { name: "x" }] })).toEqual(["t_3", "t_1"]);
    expect(layoutOrder({ tabs: "t_1" })).toBeNull();
    expect(layoutOrder(null)).toBeNull();
  });

  it("puts the sessions the order names in its order, drops unknown ids, and appends new ones in the core's order", () => {
    const listed = [s("t_1"), s("t_2"), s("t_4"), s("t_5")];
    // `t_9` was closed (not listed): dropped. `t_4` and `t_5` are new (or an agent's): at the end, oldest first.
    expect(ids(arrange(listed, ["t_9", "t_2", "t_1"]))).toEqual(["t_2", "t_1", "t_4", "t_5"]);
    expect(ids(arrange(listed, []))).toEqual(["t_1", "t_2", "t_4", "t_5"]);
  });

  it("is stable across a re-list: arranging again with its own result changes nothing", () => {
    const first = arrange([s("t_1"), s("t_2"), s("t_3")], ["t_3", "t_1"]);
    expect(ids(arrange([s("t_1"), s("t_2"), s("t_3")], ids(first)))).toEqual(ids(first));
  });

  it("moves a tab to the index the strip asks, clamped, and ignores an unknown id", () => {
    const order = ["a", "b", "c", "d"];
    expect(moveTo(order, "a", 2)).toEqual(["b", "c", "a", "d"]);
    expect(moveTo(order, "d", 0)).toEqual(["d", "a", "b", "c"]);
    expect(moveTo(order, "b", 99)).toEqual(["a", "c", "d", "b"]);
    expect(moveTo(order, "b", -3)).toEqual(["b", "a", "c", "d"]);
    expect(moveTo(order, "z", 1)).toEqual(order);
  });

  it("steps a tab left or right, and leaves it at the end it would leave", () => {
    const order = ["a", "b", "c"];
    expect(step(order, "b", -1)).toEqual(["b", "a", "c"]);
    expect(step(order, "b", 1)).toEqual(["a", "c", "b"]);
    expect(step(order, "a", -1)).toEqual(order);
    expect(step(order, "c", 1)).toEqual(order);
  });

  it("places a duplicate right after its original, or at the end when the original is gone", () => {
    expect(placeAfter(["a", "b", "c"], "n", "a")).toEqual(["a", "n", "b", "c"]);
    expect(placeAfter(["a", "b", "c"], "n", "c")).toEqual(["a", "b", "c", "n"]);
    expect(placeAfter(["a", "b"], "n", "gone")).toEqual(["a", "b", "n"]);
    // Already listed at the end (a re-list came first): moved, not repeated.
    expect(placeAfter(["a", "b", "n"], "n", "a")).toEqual(["a", "n", "b"]);
  });

  it("compares orders", () => {
    expect(sameOrder(["a", "b"], ["a", "b"])).toBe(true);
    expect(sameOrder(["a", "b"], ["b", "a"])).toBe(false);
    expect(sameOrder(["a"], ["a", "b"])).toBe(false);
  });
});

describe("the tabs the strip keeps", () => {
  it("keeps the longest run already in order, so one moved tab is the only one drawn anew", () => {
    // Drawn a b c d, asked b c a d: a moved; b, c and d keep their nodes.
    expect([...steady([2, 0, 1, 3])].sort()).toEqual([1, 2, 3]);
    expect([...steady([0, 1, 2])].sort()).toEqual([0, 1, 2]);
    expect(steady([]).size).toBe(0);
  });
});

describe("an agent's session in the order (decision 23)", () => {
  const p = (id: string) => ({ id, agent: false });
  const a = (id: string) => ({ id, agent: true });

  it("puts a new session of the person's after the placed tabs, an unplaced agent's at the end in opening order", () => {
    const { sessions, order } = settle([p("t_1"), a("t_2"), p("t_3"), a("t_4"), p("t_5")], ["t_3", "t_9", "t_1"]);
    expect(ids(sessions)).toEqual(["t_3", "t_1", "t_5", "t_2", "t_4"]);
    expect(order).toEqual(["t_3", "t_1", "t_5"]);
  });

  it("keeps a placed agent's session where the order puts it", () => {
    expect(ids(settle([p("t_1"), a("t_2"), p("t_3")], ["t_2", "t_1"]).sessions)).toEqual(["t_2", "t_1", "t_3"]);
  });

  it("places, after a move, the strip up to the last placed tab, the moved one counted", () => {
    expect(afterMove(["t_1", "t_3", "t_2", "t_4"], ["t_3", "t_1"], "t_1")).toEqual(["t_1", "t_3"]);
    expect(afterMove(["t_3", "t_4", "t_1", "t_2"], ["t_3", "t_1"], "t_4")).toEqual(["t_3", "t_4", "t_1"]);
    expect(afterMove(["t_3", "t_1", "t_4", "t_2"], ["t_3", "t_1"], "t_4")).toEqual(["t_3", "t_1", "t_4"]);
    expect(afterMove(["t_3", "t_2", "t_4", "t_1"], ["t_3", "t_1"], "t_1")).toEqual(["t_3", "t_2", "t_4", "t_1"]);
    expect(afterMove(["t_2"], [], "t_2")).toEqual(["t_2"]);
  });
});
