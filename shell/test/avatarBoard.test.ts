// The tangram configurator's geometry (ui/brand/avatarBoard.ts): corners, moving within range,
// turning and flipping about a piece's centre, framing like the built-ins, and the server's range rules.

import type { AvatarPlace } from "@bindings/AvatarPlace";
import { describe, expect, it } from "vitest";
import {
  PARALLELOGRAM,
  boundsOf,
  centreOf,
  centred,
  cornersOf,
  customAvatar,
  dragged,
  figureProblem,
  flipped,
  moved,
  normaliseAngle,
  overlaps,
  placesOfFigure,
  rotated,
  startDrag,
  startingFigure,
  toBoard,
  turned,
} from "../src/ui/brand/avatarBoard";
import { AVATAR_FIGURE_CHOICES, workspaceFace } from "../src/ui/brand/avatarFace";
import { FIGURES } from "../src/ui/brand/tangramFigures";

const place = (x: number, y: number, angle = 0, mirrored = false): AvatarPlace => ({ x, y, angle, mirrored });
const near = (a: readonly number[], b: readonly number[]) => {
  a.forEach((v, i) => { expect(v).toBeCloseTo(b[i] ?? NaN, 4); });
};

describe("normaliseAngle and turned", () => {
  it("keeps angles in (-180, 180]", () => {
    expect(normaliseAngle(180)).toBe(180);
    expect(normaliseAngle(-180)).toBe(180);
    expect(normaliseAngle(225)).toBe(-135);
    expect(normaliseAngle(-225)).toBe(135);
    expect(normaliseAngle(720)).toBe(0);
    expect(normaliseAngle(-45)).toBe(-45);
  });

  it("turns by 45° steps and wraps", () => {
    expect(turned(135, 45)).toBe(180);
    expect(turned(180, 45)).toBe(-135);
    expect(turned(-135, -45)).toBe(180);
    expect(turned(10, 0)).toBe(0);
  });
});

describe("cornersOf", () => {
  it("places the shape by translate then rotate (clockwise, y down)", () => {
    // The medium triangle's corner (4, 0) turned 90° clockwise goes to (0, 4).
    const corners = cornersOf(2, place(1, 1, 90));
    near(corners[0] ?? [], [1, 1]);
    near(corners[1] ?? [], [1, 5]);
    near(corners[2] ?? [], [-3, 1]);
  });

  it("mirrors the parallelogram alone, before turning", () => {
    near(cornersOf(PARALLELOGRAM, place(0, 0, 0, true))[2] ?? [], [-6, 2]);
    // Any other piece ignores the flag.
    near(cornersOf(3, place(0, 0, 0, true))[1] ?? [], [2.8284, 0]);
  });
});

describe("rotated and flipped", () => {
  it("turns about the piece's centre", () => {
    const p = place(5, 5, 0);
    const r = rotated(0, p, 45);
    expect(r.angle).toBe(45);
    near(centreOf(0, r), centreOf(0, p));
  });

  it("flips the parallelogram in place, nothing else", () => {
    const p = place(5, 5, 45);
    const f = flipped(PARALLELOGRAM, p);
    expect(f.mirrored).toBe(true);
    near(centreOf(PARALLELOGRAM, f), centreOf(PARALLELOGRAM, p));
    expect(flipped(1, p)).toBe(p);
  });

  it("moves within the range", () => {
    expect(moved(place(13.8, -0.8), 1, -1)).toEqual(place(14, -1));
  });
});

describe("centred, figureProblem and customAvatar", () => {
  it("leaves every built-in figure where it is (they are already centred)", () => {
    for (const figure of AVATAR_FIGURE_CHOICES) {
      const places = placesOfFigure(figure);
      const framed = centred(places);
      framed.forEach((p, i) => { expect(Math.hypot(p.x - (places[i]?.x ?? NaN), p.y - (places[i]?.y ?? NaN))).toBeLessThan(0.001); });
      expect(figureProblem(framed)).toBeNull();
    }
  });

  it("centres a figure moved off the frame's centre, rounded to 4 places", () => {
    const shifted = placesOfFigure("swan").map((p) => moved(p, -1.23456, 0.5));
    const framed = centred(shifted);
    const b = boundsOf(framed);
    expect((b.minX + b.maxX) / 2).toBeCloseTo(6.5, 3);
    expect((b.minY + b.maxY) / 2).toBeCloseTo(6.5, 3);
    for (const p of framed) expect(Math.round(p.x * 10_000) / 10_000).toBe(p.x);
  });

  it("refuses a figure larger than the frame", () => {
    const spread = placesOfFigure("cat");
    spread[0] = place(-1, -1, 0);
    spread[1] = place(14, 14, 180);
    expect(customAvatar(spread, "iris")).toBe("too-big");
  });

  it("refuses a mirrored piece other than the parallelogram, or an angle off 45°", () => {
    const places = placesOfFigure("cat");
    expect(figureProblem(places.map((p, i) => (i === 0 ? { ...p, mirrored: true } : p)))).toBe("out-of-range");
    expect(figureProblem(places.map((p, i) => (i === 0 ? { ...p, angle: p.angle + 360 } : p)))).toBe("out-of-range");
    expect(figureProblem(places.slice(1))).toBe("out-of-range");
  });

  it("answers the custom avatar to send", () => {
    const avatar = customAvatar(placesOfFigure("fox"), "sage");
    expect(avatar).toMatchObject({ kind: "custom", colouring: "sage" });
    expect(typeof avatar === "object" && avatar.kind === "custom" ? avatar.places.length : 0).toBe(7);
  });
});

describe("placesOfFigure and startingFigure", () => {
  it("converts the shell's tuples, angles normalised", () => {
    const [x, y, a] = FIGURES.cat?.places[2] ?? [0, 0, 0];
    expect(placesOfFigure("cat")[2]).toEqual({ x, y, angle: normaliseAngle(a), mirrored: false });
  });

  it("starts from the stored figure, the stored custom one, or the slug's", () => {
    expect(startingFigure("w", { kind: "figure", figure: "duck", colouring: "honey" })).toEqual({ places: placesOfFigure("duck"), colouring: "honey" });
    const custom = placesOfFigure("heart");
    expect(startingFigure("w", { kind: "custom", colouring: "iris", places: custom })).toEqual({ places: custom, colouring: "iris" });
    const face = workspaceFace("w");
    const fromImage = startingFigure("w", { kind: "image", mime: "image/png", data: "AA==" });
    expect(fromImage.colouring).toBe(face.colouring);
    expect(startingFigure("w", null)).toEqual(fromImage);
  });
});

describe("overlaps", () => {
  it("finds none in a built-in figure", () => {
    for (const figure of AVATAR_FIGURE_CHOICES) expect(overlaps(placesOfFigure(figure))).toEqual([]);
  });

  it("finds two pieces laid on each other", () => {
    const places = placesOfFigure("cat");
    places[4] = { ...(places[3] ?? place(0, 0)) };
    expect(overlaps(places)).toContainEqual([3, 4]);
  });
});

describe("toBoard, startDrag and dragged (the pointer on the board)", () => {
  // The board at 400 px for its 18-unit view, from (-2.5, -2.5), placed at (100, 50) on screen.
  const k = 400 / 18;
  const ctm = { a: k, b: 0, c: 0, d: k, e: 100 + 2.5 * k, f: 50 + 2.5 * k };
  const screen = (x: number, y: number) => [ctm.a * x + ctm.e, ctm.d * y + ctm.f] as const;

  it("turns client pixels into board units by the inverse of the screen matrix", () => {
    near(toBoard(ctm, 100, 50) ?? [], [-2.5, -2.5]);
    near(toBoard(ctm, ...screen(6.5, 3)) ?? [], [6.5, 3]);
    // A turned and sheared matrix too.
    const m = { a: 2, b: 1, c: -1, d: 3, e: 10, f: 20 };
    near(toBoard(m, 2 * 4 - 5 + 10, 4 + 3 * 5 + 20) ?? [], [4, 5]);
    expect(toBoard({ a: 0, b: 0, c: 0, d: 0, e: 0, f: 0 }, 1, 1)).toBeNull();
  });

  it("moves the piece 1:1 with the pointer, the grabbed point staying under it, however many moves", () => {
    const live = place(3, 4, 45);
    const start = startDrag(live, [4, 5]);
    for (let i = 1; i <= 20; i++) {
      const next = dragged(start, [4 + i * 0.1, 5 - i * 0.05]);
      // The store merges each new place into the object it holds: the drag must not follow it.
      Object.assign(live, next);
    }
    expect(live.x).toBeCloseTo(5, 6);
    expect(live.y).toBeCloseTo(3, 6);
    expect(live.angle).toBe(45);
  });

  it("keeps a dragged place within the server's range", () => {
    const start = startDrag(place(13, -0.5), [13, -0.5]);
    expect(dragged(start, [20, -9])).toEqual(place(14, -1));
  });
});
