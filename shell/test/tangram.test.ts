// The tangram loader's choreography (src/ui/brand/tangram.ts): random squares and figures, never
// the same figure twice in a row, no piece turning more than 180° in a glide, and a still square
// under reduced motion. Geometry is checked by the outlines the poses draw.

import { describe, expect, it } from "vitest";
import { createLoaderSequence, figurePoses, settle, squarePoses, stillSquare, type LoaderFrame, type Pose } from "../src/ui/brand/tangram";
import { FIGURES, LOADER_SQUARE, PIECES, SHAPES, type ShapeKind } from "../src/ui/brand/tangramFigures";

/** A seeded generator (mulberry32), so a failure can be replayed. */
function seeded(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** The outline a pose draws: its corners, rounded and sorted, so equal outlines compare equal. */
function outline(p: Pose, shape: ShapeKind): string[] {
  const c = Math.cos((p.a * Math.PI) / 180);
  const s = Math.sin((p.a * Math.PI) / 180);
  return SHAPES[shape]
    .map(([x0, y]) => {
      const x = x0 * p.s;
      return `${(p.x + x * c - y * s).toFixed(2)},${(p.y + x * s + y * c).toFixed(2)}`;
    })
    .map((v) => v.replace(/-0\.00/g, "0.00"))
    .sort();
}

const shapes = PIECES.map((p) => p.shape);

function frames(seed: number, count: number): LoaderFrame[] {
  const seq = createLoaderSequence({ reducedMotion: false, random: seeded(seed) });
  const out = [seq.first];
  for (let i = 0; i < count; i++) {
    const f = seq.next();
    if (f === null) throw new Error("the sequence stopped");
    out.push(f);
  }
  return out;
}

describe("tangram loader sequence", () => {
  it("alternates squares and figures, never the same figure twice in a row", () => {
    for (const seed of [1, 2, 3, 42, 1234]) {
      const list = frames(seed, 400);
      list.forEach((f, i) => { expect(f.kind).toBe(i % 2 === 0 ? "square" : "figure"); });
      const figures = list.filter((f) => f.kind === "figure").map((f) => f.figure);
      for (let i = 1; i < figures.length; i++) expect(figures[i]).not.toBe(figures[i - 1]);
      // Over 200 figures, every one of them shows up.
      expect(new Set(figures)).toEqual(new Set(Object.keys(FIGURES)));
    }
  });

  it("turns no piece more than 180° in a glide; the square at most 45°, the parallelogram 90°", () => {
    for (const seed of [7, 8, 9]) {
      const list = frames(seed, 400);
      for (let i = 1; i < list.length; i++) {
        const prev = list[i - 1]?.poses ?? [];
        list[i]?.poses.forEach((p, k) => {
          const turn = Math.abs(p.a - (prev[k]?.a ?? NaN));
          expect(turn).toBeLessThanOrEqual(180);
          if (PIECES[k]?.shape === "q") expect(turn).toBeLessThanOrEqual(45 + 1e-9);
          if (PIECES[k]?.shape === "p") expect(turn).toBeLessThanOrEqual(90 + 1e-9);
        });
      }
    }
  });

  it("draws exactly the squares and figures it names, whatever angle it settles on", () => {
    for (const f of frames(5, 120)) {
      const expected = f.kind === "square" ? squarePoses(f.turn, f.flip) : figurePoses(f.figure ?? "");
      f.poses.forEach((p, k) => {
        const shape = shapes[k] ?? "l";
        const e = expected[k];
        if (e === undefined) throw new Error("missing pose");
        expect(outline(p, shape)).toEqual(outline(e, shape));
      });
    }
  });

  it("shows figures upright and unmirrored, and mirrors the parallelogram only in flipped squares", () => {
    for (const f of frames(11, 200)) {
      const p = f.poses[6];
      expect(p?.s).toBe(f.kind === "square" && f.flip ? -1 : 1);
      if (f.kind === "figure") expect(f.turn).toBe(0);
      // Only the parallelogram is ever mirrored.
      f.poses.slice(0, 6).forEach((q) => { expect(q.s).toBe(1); });
    }
  });

  it("uses both colourings, every quarter turn, flipped and not; a figure keeps its square's colouring", () => {
    const list = frames(3, 400);
    const squares = list.filter((f) => f.kind === "square");
    expect(new Set(squares.map((f) => f.colouring))).toEqual(new Set(["plumPair", "pinwheel"]));
    expect(new Set(squares.map((f) => f.turn))).toEqual(new Set([0, 90, 180, 270]));
    expect(new Set(squares.map((f) => f.flip))).toEqual(new Set([true, false]));
    for (let i = 1; i < list.length; i += 2) expect(list[i]?.colouring).toBe(list[i - 1]?.colouring);
  });

  it("is a still plum-pair square under reduced motion", () => {
    const seq = createLoaderSequence({ reducedMotion: true, random: seeded(1) });
    expect(seq.first).toEqual(stillSquare());
    expect(seq.first.colouring).toBe("plumPair");
    expect(seq.first.turn).toBe(0);
    expect(seq.first.flip).toBe(false);
    expect(seq.next()).toBeNull();
    expect(seq.next()).toBeNull();
  });
});

describe("tangram geometry", () => {
  it("turns and flips the square as the mockup's keyframes do", () => {
    // The mockup's second segment: turned 90°, flipped (styles.css, tg-* at 12.5%).
    const p = squarePoses(90, true);
    expect(outline(p[0] as Pose, "l")).toEqual(outline({ x: 6.5, y: 6.5, a: -45, s: 1 }, "l"));
    expect(outline(p[1] as Pose, "l")).toEqual(outline({ x: 6.5, y: 6.5, a: -135, s: 1 }, "l"));
    expect(outline(p[2] as Pose, "m")).toEqual(outline({ x: 2.5, y: 10.5, a: -90, s: 1 }, "m"));
    expect(outline(p[3] as Pose, "s")).toEqual(outline({ x: 8.5, y: 8.5, a: 45, s: 1 }, "s"));
    expect(outline(p[5] as Pose, "q")).toEqual(outline({ x: 4.5, y: 8.5, a: -45, s: 1 }, "q"));
    expect(outline(p[6] as Pose, "p")).toEqual(outline({ x: 4.5, y: 8.5, a: 90, s: -1 }, "p"));
  });

  it("keeps the square within the 13×13 frame, whatever the turn and flip", () => {
    for (const turn of [0, 90, 180, 270] as const) {
      for (const flip of [false, true]) {
        squarePoses(turn, flip).forEach((p, k) => {
          for (const v of outline(p, shapes[k] ?? "l")) {
            const [x, y] = v.split(",").map(Number);
            expect(x).toBeGreaterThanOrEqual(2.49);
            expect(x).toBeLessThanOrEqual(10.51);
            expect(y).toBeGreaterThanOrEqual(2.49);
            expect(y).toBeLessThanOrEqual(10.51);
          }
        });
      }
    }
    expect(LOADER_SQUARE[0]).toEqual([6.5, 6.5, -135]);
  });

  it("settles a symmetric piece on the corner that turns least", () => {
    const from: Pose = { x: 0, y: 0, a: 0, s: 1 };
    const to: Pose = { x: 5, y: 5, a: 80, s: 1 };
    const q = settle(from, to, "q");
    expect(Math.abs(q.a)).toBeLessThanOrEqual(45);
    expect(outline(q, "q")).toEqual(outline(to, "q"));
    const t = settle({ x: 0, y: 0, a: 350, s: 1 }, { x: 1, y: 1, a: -10, s: 1 }, "l");
    expect(t.a).toBe(350);
  });
});
