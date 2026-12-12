// The tangram's seven pieces and the figures the loader glides through, copied from the logo
// mockup (.papote/design/papote-logo/ideas.html, card 3c, symbols tg-* and i-tg-f-*).
//
// Units: the whole square is 8×8. Each piece is drawn once at the origin and placed by
// translate(x y) rotate(a); the loader's frame is 13×13, every figure's box centred on 6.5 6.5.
// Adding a figure is adding an entry to FIGURES: seven [x, y, angle] in PIECES' order
// (L1, L2, M, S1, S2, Q, P), all upright and with the parallelogram unmirrored.

/** A piece's outline at the origin, in tangram units. */
export const SHAPES = {
  /** Large triangle, legs 4√2, right angle at the origin. */
  l: [[0, 0], [5.6569, 0], [0, 5.6569]],
  /** Medium triangle, legs 4. */
  m: [[0, 0], [4, 0], [0, 4]],
  /** Small triangle, legs 2√2. */
  s: [[0, 0], [2.8284, 0], [0, 2.8284]],
  /** Square, side 2√2. */
  q: [[0, 0], [2.8284, 0], [2.8284, 2.8284], [0, 2.8284]],
  /** Parallelogram, sides 4 and 2√2; scale(-1, 1) mirrors it. */
  p: [[0, 0], [4, 0], [6, 2], [2, 2]],
} as const satisfies Record<string, readonly (readonly [number, number])[]>;

export type ShapeKind = keyof typeof SHAPES;

/** The seven pieces, in the order every figure lists them. */
export const PIECES = [
  { id: "l1", shape: "l" },
  { id: "l2", shape: "l" },
  { id: "m", shape: "m" },
  { id: "s1", shape: "s" },
  { id: "s2", shape: "s" },
  { id: "q", shape: "q" },
  { id: "p", shape: "p" },
] as const satisfies readonly { id: string; shape: ShapeKind }[];

export type PieceId = (typeof PIECES)[number]["id"];

/** One piece's place: translate(x y) rotate(a deg). */
export type Place = readonly [x: number, y: number, a: number];
/** Seven places, in PIECES' order. */
export type Arrangement = readonly [Place, Place, Place, Place, Place, Place, Place];

/** The square in the 8×8 box: the logo. */
export const LOGO_SQUARE: Arrangement = [
  [4, 4, -135],
  [4, 4, -45],
  [0, 8, -90],
  [2, 2, 135],
  [4, 4, 45],
  [0, 4, -45],
  [2, 6, 0],
];

/** The loader's frame: 13×13, with the square centred in it. */
export const FRAME = 13;
export const FRAME_CENTRE = 6.5;
export const LOADER_SQUARE: Arrangement = LOGO_SQUARE.map(([x, y, a]) => [x + 2.5, y + 2.5, a] as const) as unknown as Arrangement;

/** The figures, each with the words a screen reader would use for it. */
export const FIGURES: Readonly<Record<string, { label: string; places: Arrangement }>> = {
  cat: {
    label: "a sitting cat",
    places: [[11.5, 8.5, 135], [3.5, 8.5, -45], [11.5, 12.5, 180], [9.5, 2.5, 135], [9.5, 2.5, -45], [7.5, 4.5, -45], [1.5, 10.5, 0]],
  },
  duck: {
    label: "a swimming duck",
    places: [[6.5, 6.5, 90], [6.5, 6.5, 0], [9.3284, 3.6716, 45], [0.8431, 6.5, -90], [9.3284, 3.6716, -90], [6.5, 0.8431, 0], [3.6716, 6.5, -45]],
  },
  arrow: {
    label: "an arrow pointing up",
    places: [[6.5, 6.5, 180], [6.5, 6.5, -90], [6.5, 9.3284, -135], [9.3284, 9.3284, 180], [3.6716, 12.1569, -90], [6.5, 9.3284, 0], [3.6716, 6.5, 45]],
  },
  fish: {
    label: "a fish",
    places: [[8.5, 3.5, 45], [8.5, 11.5, -135], [0.5, 7.5, -90], [2.5, 9.5, -135], [2.5, 9.5, 135], [8.5, 3.5, -45], [2.5, 9.5, 0]],
  },
  heart: {
    label: "a heart",
    places: [[6.5, 6.5, 90], [6.5, 6.5, 0], [9.3284, 3.6716, 45], [3.6716, 6.5, -90], [3.6716, 3.6716, 180], [0.8431, 3.6716, 0], [9.3284, 0.8431, 45]],
  },
  swan: {
    label: "a swan",
    places: [[7.5, 12.5, -135], [7.5, 4.5, -45], [7.5, 8.5, 180], [9.5, 6.5, 135], [9.5, 6.5, 45], [1.5, 2.5, -45], [5.5, 2.5, 90]],
  },
  house: {
    label: "a house",
    places: [[6.5, 7.9142, 180], [6.5, 7.9142, -90], [3.6716, 10.7426, -135], [0.8431, 10.7426, -90], [9.3284, 10.7426, 180], [9.3284, 7.9142, 0], [3.6716, 10.7426, -45]],
  },
  fox: {
    label: "a sitting fox",
    places: [[0.8431, 6.5, 0], [6.5, 12.1569, 180], [3.6716, 6.5, -135], [0.8431, 3.6716, -90], [6.5, 3.6716, 180], [6.5, 9.3284, 0], [6.5, 9.3284, -45]],
  },
  /** Papote's square, the app icon (LOADER_SQUARE): a workspace may choose it, never gets it from its slug. */
  square: {
    label: "Papote's square",
    places: LOADER_SQUARE,
  },
};

/** The two colourings: the pieces painted with the ink (plum, or cream on dark); the rest are tangerine. */
export const COLOURINGS = {
  /** The logo's: the two large triangles. */
  plumPair: new Set<PieceId>(["l1", "l2"]),
  /** The pinwheel: L2, M and S1. */
  pinwheel: new Set<PieceId>(["l2", "m", "s1"]),
} as const;

export type Colouring = keyof typeof COLOURINGS;

/** A polygon's points attribute for a shape. */
export function shapePoints(kind: ShapeKind): string {
  return SHAPES[kind].map(([x, y]) => `${x},${y}`).join(" ");
}

/**
 * Not a loader figure: the square with one piece fallen out, for "could not reach" and "could not
 * load" (logo mockup, empty-states.html, symbol f-slip). The square sits 1.5 right of the loader's
 * place; its top-left small triangle lies on the ground at the left, apex up, leaving its notch.
 */
export const SLIPPED_SQUARE: Arrangement = [
  [8, 6.5, -135],
  [8, 6.5, -45],
  [4, 10.5, -90],
  [1.95, 8.5, 45],
  [8, 6.5, 45],
  [4, 6.5, -45],
  [6, 8.5, 0],
];
