// What the person draws on a capture: each tool's annotation, what is kept, Undo, and the paint
// order onto the picture.

import { describe, expect, it } from "vitest";
import {
  MIN_SHAPE_LENGTH, TOOLS, PENS, arrowWings, begin, extend, fontFor, haloFor, isWorthKeeping, keep, paint, undo,
  type Annotation, type Paintable,
} from "../src/capture/annotations";

/** A 2D context that writes down what it is asked to do. */
function recorder() {
  const calls: string[] = [];
  const log = (name: string) => (...args: unknown[]) => { calls.push(`${name}(${args.map((a) => (typeof a === "number" ? Math.round(a) : typeof a)).join(",")})`); };
  const c = {
    drawImage: log("drawImage"), beginPath: log("beginPath"), moveTo: log("moveTo"), lineTo: log("lineTo"), rect: log("rect"),
    ellipse: log("ellipse"), stroke: log("stroke"), strokeText: log("strokeText"), fillText: log("fillText"),
    strokeStyle: "", fillStyle: "", lineWidth: 0, lineCap: "butt", lineJoin: "miter", font: "", textBaseline: "alphabetic",
  };
  return { c: c as unknown as Paintable, calls, state: c };
}

describe("the tools and colours", () => {
  it("are Pen, Rectangle, Ellipse, Arrow and Text, in four colours", () => {
    expect(TOOLS.map((t) => t.tool)).toEqual(["pen", "rectangle", "ellipse", "arrow", "text"]);
    expect(PENS.map((p) => p.pen)).toEqual(["red", "yellow", "green", "blue"]);
  });
});

describe("drawing one annotation", () => {
  it("grows a pen stroke point by point", () => {
    let s = begin("pen", "#ff3b30", 8, { x: 1, y: 1 });
    s = extend(s, { x: 2, y: 3 });
    s = extend(s, { x: 4, y: 5 });
    expect(s).toEqual({ kind: "stroke", color: "#ff3b30", width: 8, points: [{ x: 1, y: 1 }, { x: 2, y: 3 }, { x: 4, y: 5 }] });
  });

  it("moves a shape's far corner with the pointer, its start staying put", () => {
    for (const tool of ["rectangle", "ellipse", "arrow"] as const) {
      const s = extend(extend(begin(tool, "#0a84ff", 4, { x: 10, y: 10 }), { x: 50, y: 20 }), { x: 80, y: 60 });
      expect(s).toEqual({ kind: tool, color: "#0a84ff", width: 4, from: { x: 10, y: 10 }, to: { x: 80, y: 60 } });
    }
  });

  it("keeps a pen click as a dot, drops a shape too small to see, and an empty text", () => {
    expect(isWorthKeeping(begin("pen", "#fff", 4, { x: 0, y: 0 }), MIN_SHAPE_LENGTH)).toBe(true);
    expect(isWorthKeeping(extend(begin("rectangle", "#fff", 4, { x: 0, y: 0 }), { x: 3, y: 3 }), MIN_SHAPE_LENGTH)).toBe(false);
    expect(isWorthKeeping(extend(begin("arrow", "#fff", 4, { x: 0, y: 0 }), { x: 6, y: 0 }), MIN_SHAPE_LENGTH)).toBe(true);
    expect(isWorthKeeping({ kind: "text", color: "#fff", size: 18, at: { x: 0, y: 0 }, text: "  " }, 0)).toBe(false);
    expect(isWorthKeeping({ kind: "text", color: "#fff", size: 18, at: { x: 0, y: 0 }, text: "here" }, 0)).toBe(true);
  });

  it("measures the smallest shape in picture pixels: twice as long on a dense screen", () => {
    const shape = extend(begin("ellipse", "#fff", 8, { x: 0, y: 0 }), { x: 8, y: 0 });
    expect(isWorthKeeping(shape, MIN_SHAPE_LENGTH)).toBe(true);
    expect(isWorthKeeping(shape, MIN_SHAPE_LENGTH * 2)).toBe(false);
  });
});

describe("the list and Undo", () => {
  const dot = begin("pen", "#ff3b30", 4, { x: 1, y: 1 });
  const box = extend(begin("rectangle", "#ffcc00", 4, { x: 0, y: 0 }), { x: 40, y: 40 });
  const word: Annotation = { kind: "text", color: "#34c759", size: 18, at: { x: 5, y: 5 }, text: "bug" };

  it("adds what is kept last, in the order drawn, and leaves the list alone otherwise", () => {
    let list: readonly Annotation[] = [];
    list = keep(list, dot, MIN_SHAPE_LENGTH);
    list = keep(list, box, MIN_SHAPE_LENGTH);
    const before = list;
    list = keep(list, { ...word, text: "" }, 0);
    expect(list).toBe(before);
    list = keep(list, word, 0);
    expect(list).toEqual([dot, box, word]);
  });

  it("takes the last annotation off, whatever its kind, one per press, and nothing from an empty list", () => {
    const list: readonly Annotation[] = [dot, box, word];
    expect(undo(list)).toEqual([dot, box]);
    expect(undo(undo(list))).toEqual([dot]);
    expect(undo(undo(undo(list)))).toEqual([]);
    const empty: readonly Annotation[] = [];
    expect(undo(empty)).toBe(empty);
    // The list it was given is not changed: the modal keeps its own.
    expect(list).toHaveLength(3);
  });
});

describe("painting", () => {
  it("draws the picture first, then each annotation in the order drawn", () => {
    const { c, calls } = recorder();
    const list: Annotation[] = [
      { kind: "rectangle", color: "#ff3b30", width: 4, from: { x: 50, y: 40 }, to: { x: 10, y: 20 } },
      { kind: "ellipse", color: "#ffcc00", width: 4, from: { x: 0, y: 0 }, to: { x: 20, y: 10 } },
      { kind: "text", color: "#0a84ff", size: 20, at: { x: 3, y: 4 }, text: "here" },
    ];
    paint(c, {} as CanvasImageSource, list);
    expect(calls).toEqual([
      "drawImage(object,0,0)",
      "beginPath()", "rect(10,20,40,20)", "stroke()",
      "beginPath()", "ellipse(10,5,10,5,0,0,6)", "stroke()",
      "strokeText(string,3,4)", "fillText(string,3,4)",
    ]);
  });

  it("draws a pen click as a dot, a line to itself", () => {
    const { c, calls } = recorder();
    paint(c, {} as CanvasImageSource, [begin("pen", "#fff", 4, { x: 7, y: 8 })]);
    expect(calls).toEqual(["drawImage(object,0,0)", "beginPath()", "moveTo(7,8)", "lineTo(7,8)", "stroke()"]);
  });

  it("gives an arrow two wings at its head, pointing back along the shaft", () => {
    const [a, b] = arrowWings({ x: 0, y: 0 }, { x: 100, y: 0 }, 4);
    // 16 px wings at 30° behind the head.
    expect(a.x).toBeCloseTo(100 - 16 * Math.cos(Math.PI / 6));
    expect(b.x).toBeCloseTo(a.x);
    expect(a.y).toBeCloseTo(-b.y);
    expect(Math.abs(a.y)).toBeCloseTo(8);
  });

  it("writes text bold with a halo that stands out from its colour", () => {
    const { c, state } = recorder();
    paint(c, {} as CanvasImageSource, [{ kind: "text", color: "#ffcc00", size: 36, at: { x: 0, y: 0 }, text: "x" }]);
    expect(state.font).toBe(fontFor(36));
    expect(fontFor(36)).toBe("bold 36px sans-serif");
    expect(state.fillStyle).toBe("#ffcc00");
    expect(haloFor("#ffcc00")).toBe("rgb(0 0 0 / 0.85)");
    expect(haloFor("#0a84ff")).toBe("rgb(255 255 255 / 0.9)");
    expect(haloFor("red")).toBe("#000");
  });
});
