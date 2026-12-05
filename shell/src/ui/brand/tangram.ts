// The tangram loader's choreography, as pure functions (no Solid, no DOM) so it can be tested:
// which square comes next (colouring, quarter turn, flip), which figure (never the same twice in
// a row), and each piece's pose so that no piece turns more than 180° in a glide.
// The mockup's loader (.papote/design/papote-logo/styles.css, "3c · the tangram loader") plays a
// fixed, pre-shuffled order; here the order is random, with the same rules.

import { COLOURINGS, FIGURES, FRAME_CENTRE, LOADER_SQUARE, PIECES, type Colouring, type PieceId, type ShapeKind } from "./tangramFigures";

/** One piece's transform: translate(x y) rotate(a deg) scale(s 1). Only the parallelogram ever has s = -1. */
export interface Pose {
  readonly x: number;
  readonly y: number;
  readonly a: number;
  readonly s: 1 | -1;
}

export type Turn = 0 | 90 | 180 | 270;

export interface LoaderFrame {
  readonly kind: "square" | "figure";
  /** The figure's key in FIGURES; null for a square. */
  readonly figure: string | null;
  /** A figure keeps the colouring of the square before it; the colour changes on the way to the next square. */
  readonly colouring: Colouring;
  readonly turn: Turn;
  readonly flip: boolean;
  /** Seven poses, in PIECES' order. */
  readonly poses: readonly Pose[];
  /** How long the frame holds once the glide into it is over, in ms. */
  readonly holdMs: number;
}

export interface LoaderSequence {
  readonly first: LoaderFrame;
  /** The frame to glide to next; null when nothing moves (reduced motion). */
  next(): LoaderFrame | null;
}

export const GLIDE_MS = 600;
export const SQUARE_HOLD_MS = 500;
export const FIGURE_HOLD_MS = 700;
export const EASING = "cubic-bezier(.65, 0, .35, 1)";

const TURNS: readonly Turn[] = [0, 90, 180, 270];
const COLOURING_KEYS = Object.keys(COLOURINGS) as Colouring[];

/** The ways a shape maps onto itself by a turn about its centre: the square every 90°, the parallelogram every 180°. */
const SYMMETRY: Record<ShapeKind, { turns: readonly number[]; centre: readonly [number, number] }> = {
  l: { turns: [0], centre: [0, 0] },
  m: { turns: [0], centre: [0, 0] },
  s: { turns: [0], centre: [0, 0] },
  q: { turns: [0, 90, 180, 270], centre: [1.4142, 1.4142] },
  p: { turns: [0, 180], centre: [3, 1] },
};

const rad = (deg: number) => (deg * Math.PI) / 180;
/** SVG's rotate(a): y points down, so a positive angle turns clockwise on screen. */
function rotate(x: number, y: number, deg: number): [number, number] {
  const c = Math.cos(rad(deg));
  const s = Math.sin(rad(deg));
  return [x * c - y * s, x * s + y * c];
}
const round = (n: number) => Math.round(n * 10_000) / 10_000;

/** The pose a place in an arrangement stands for. */
function poseOf([x, y, a]: readonly [number, number, number]): Pose {
  return { x, y, a, s: 1 };
}

/**
 * The square turned a quarter turn about the frame's centre, mirrored first if `flip`.
 * Mirroring x → 13 - x maps a triangle or the square at angle a onto the same shape at 90 - a
 * (they are symmetric about their diagonal); the parallelogram has no such symmetry, so it goes to
 * -a with scale(-1, 1).
 */
export function squarePoses(turn: Turn, flip: boolean): Pose[] {
  return LOADER_SQUARE.map((place, i) => {
    const y = place[1];
    let [x, , a] = place;
    let s: 1 | -1 = 1;
    if (flip) {
      x = 2 * FRAME_CENTRE - x;
      if (PIECES[i]?.shape === "p") {
        a = -a;
        s = -1;
      } else a = 90 - a;
    }
    const [dx, dy] = rotate(x - FRAME_CENTRE, y - FRAME_CENTRE, turn);
    return { x: round(FRAME_CENTRE + dx), y: round(FRAME_CENTRE + dy), a: a + turn, s };
  });
}

export function figurePoses(name: string): Pose[] {
  const figure = FIGURES[name];
  if (figure === undefined) throw new Error(`Unknown tangram figure: ${name}`);
  return figure.places.map(poseOf);
}

/**
 * `to`, written so that its angle is the closest to `from`'s: the same angle give or take whole
 * turns, and for the square and the parallelogram, the same outline turned about its own centre
 * (which moves the corner the transform turns about). The result draws exactly what `to` draws.
 */
export function settle(from: Pose, to: Pose, shape: ShapeKind): Pose {
  const sym = SYMMETRY[shape];
  const centre: [number, number] = [sym.centre[0] * to.s, sym.centre[1]];
  const [cx, cy] = rotate(centre[0], centre[1], to.a);
  let best: Pose = to;
  let bestDelta = Infinity;
  for (const k of sym.turns) {
    const a = to.a + k;
    const unwrapped = a + 360 * Math.round((from.a - a) / 360);
    const [kx, ky] = rotate(centre[0], centre[1], a);
    const candidate: Pose = { x: round(to.x + cx - kx), y: round(to.y + cy - ky), a: unwrapped, s: to.s };
    const delta = Math.abs(unwrapped - from.a);
    if (delta < bestDelta - 1e-9) {
      best = candidate;
      bestDelta = delta;
    }
  }
  return best;
}

/** Every piece of `to` settled against the matching piece of `from`. */
export function settleAll(from: readonly Pose[], to: readonly Pose[]): Pose[] {
  return to.map((pose, i) => {
    const prev = from[i];
    const piece = PIECES[i];
    return prev === undefined || piece === undefined ? pose : settle(prev, pose, piece.shape);
  });
}

/** Whether a piece wears the ink (plum, cream on dark) in a colouring; otherwise tangerine. */
export function inked(colouring: Colouring, piece: PieceId): boolean {
  return COLOURINGS[colouring].has(piece);
}

/** The still frame: the logo's square, plum pair, upright. What reduced motion shows. */
export function stillSquare(): LoaderFrame {
  return { kind: "square", figure: null, colouring: "plumPair", turn: 0, flip: false, poses: squarePoses(0, false), holdMs: Infinity };
}

function pick<T>(items: readonly T[], random: () => number): T {
  const i = Math.min(items.length - 1, Math.floor(random() * items.length));
  const item = items[i];
  if (item === undefined) throw new Error("pick from an empty list");
  return item;
}

/**
 * The loader's endless sequence: a square, a figure, a square, … Each square has a random
 * colouring, quarter turn and flip; each figure is random but never the one just shown.
 * Under reduced motion it is the still square and nothing after it.
 */
export function createLoaderSequence(options: { reducedMotion: boolean; random?: () => number; figures?: readonly string[] }): LoaderSequence {
  const random = options.random ?? Math.random;
  const names = options.figures ?? Object.keys(FIGURES);
  if (options.reducedMotion || names.length === 0) {
    return { first: stillSquare(), next: () => null };
  }

  const square = (from: readonly Pose[] | null): LoaderFrame => {
    const turn = pick(TURNS, random);
    const flip = random() < 0.5;
    const poses = squarePoses(turn, flip);
    return {
      kind: "square",
      figure: null,
      colouring: pick(COLOURING_KEYS, random),
      turn,
      flip,
      poses: from === null ? poses : settleAll(from, poses),
      holdMs: SQUARE_HOLD_MS,
    };
  };

  let current = square(null);
  let lastFigure: string | null = null;
  const first = current;
  return {
    first,
    next() {
      if (current.kind === "square") {
        const choices = names.length > 1 ? names.filter((n) => n !== lastFigure) : names;
        const name = pick(choices, random);
        lastFigure = name;
        current = {
          kind: "figure",
          figure: name,
          colouring: current.colouring,
          turn: 0,
          flip: false,
          poses: settleAll(current.poses, figurePoses(name)),
          holdMs: FIGURE_HOLD_MS,
        };
      } else {
        current = square(current.poses);
      }
      return current;
    },
  };
}

/** A pose as a CSS transform; the same three functions every time, so a transition interpolates each. */
export function poseTransform(p: Pose): string {
  return `translate(${p.x}px, ${p.y}px) rotate(${p.a}deg) scale(${p.s}, 1)`;
}
