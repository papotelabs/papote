// The tangram configurator's geometry (Settings › This workspace › Avatar › Make your own…): where a
// placed piece's corners fall, moving a piece within the server's range, turning and flipping a
// piece about its own centre, framing a figure like the built-ins (its box centred on 6.5 6.5) and
// the server's rules for a custom avatar (`WorkspaceAvatar::validate`). Pure (no Solid, no DOM), so
// it can be tested; the board is settings/AvatarBoard.tsx.
//
// A place is drawn as translate(x y) rotate(angle), with scale(-1, 1) first for a mirrored
// parallelogram: a corner (px, py) of the shape goes to (x, y) + R(angle)·(±px, py).

import type { AvatarPlace } from "@bindings/AvatarPlace";
import type { WorkspaceAvatar as AvatarChoice } from "@bindings/WorkspaceAvatar";
import { workspaceFace, type AvatarColouring, type AvatarFigure } from "./avatarFace";
import { FIGURES, FRAME, FRAME_CENTRE, PIECES, SHAPES, type Place } from "./tangramFigures";

export type Point = readonly [x: number, y: number];

/** The range the server takes for a place's x and y (`AVATAR_PLACE_RANGE`). */
export const PLACE_MIN = -1;
export const PLACE_MAX = 14;
/** How much two pieces must cross, in figure units, before they count as overlapping. */
const OVERLAP_SLACK = 0.05;
/** The index of the parallelogram, the only piece that may be mirrored. */
export const PARALLELOGRAM = PIECES.findIndex((p) => p.shape === "p");

const rad = (deg: number) => (deg * Math.PI) / 180;

/** An angle in degrees as the server takes it: in (-180, 180]. */
export function normaliseAngle(angle: number): number {
  const a = ((angle % 360) + 360) % 360;
  return a > 180 ? a - 360 : a;
}

/** The angle a turn of `by` degrees gives, normalised and a multiple of 45. */
export function turned(angle: number, by: number): number {
  return normaliseAngle(Math.round((angle + by) / 45) * 45);
}

/** Where piece `index`'s corners are once placed. */
export function cornersOf(index: number, place: AvatarPlace): Point[] {
  const shape = PIECES[index]?.shape ?? "s";
  const c = Math.cos(rad(place.angle));
  const s = Math.sin(rad(place.angle));
  const flip = place.mirrored && index === PARALLELOGRAM ? -1 : 1;
  return SHAPES[shape].map(([px, py]) => {
    const fx = px * flip;
    return [place.x + fx * c - py * s, place.y + fx * s + py * c] as const;
  });
}

/** The centre of a placed piece (the mean of its corners). */
export function centreOf(index: number, place: AvatarPlace): Point {
  const corners = cornersOf(index, place);
  const x = corners.reduce((sum, [cx]) => sum + cx, 0) / corners.length;
  const y = corners.reduce((sum, [, cy]) => sum + cy, 0) / corners.length;
  return [x, y];
}

const clamp = (n: number) => Math.min(PLACE_MAX, Math.max(PLACE_MIN, n));

/** The place moved by (dx, dy), its origin kept within the server's range. */
export function moved(place: AvatarPlace, dx: number, dy: number): AvatarPlace {
  return { ...place, x: clamp(place.x + dx), y: clamp(place.y + dy) };
}

/** An element's screen matrix (`getScreenCTM()`): screen = (a·x + c·y + e, b·x + d·y + f). */
export interface ScreenMatrix { a: number; b: number; c: number; d: number; e: number; f: number }

/** A point on screen (client pixels) in the units of the element whose screen matrix is `m`; null if it is singular. */
export function toBoard(m: ScreenMatrix, clientX: number, clientY: number): Point | null {
  const det = m.a * m.d - m.b * m.c;
  if (!det) return null;
  const x = clientX - m.e;
  const y = clientY - m.f;
  return [(m.d * x - m.c * y) / det, (m.a * y - m.b * x) / det];
}

/** A drag under way: the place it started from, copied (a store's live object would follow the moves), and where it was grabbed. */
export interface DragStart { from: AvatarPlace; grab: Point }

export function startDrag(place: AvatarPlace, grab: Point): DragStart {
  return { from: { x: place.x, y: place.y, angle: place.angle, mirrored: place.mirrored }, grab };
}

/** The place a drag gives with the pointer at `pointer`: moved as far as the pointer from where it grabbed, so the grabbed point stays under it. */
export function dragged(start: DragStart, pointer: Point): AvatarPlace {
  return moved(start.from, pointer[0] - start.grab[0], pointer[1] - start.grab[1]);
}

/** The place with `change` applied, moved so the piece's centre stays where it was. */
function aboutCentre(index: number, place: AvatarPlace, change: Partial<AvatarPlace>): AvatarPlace {
  const [bx, by] = centreOf(index, place);
  const next = { ...place, ...change };
  const [ax, ay] = centreOf(index, next);
  return { ...next, x: clamp(next.x + bx - ax), y: clamp(next.y + by - ay) };
}

/** Piece `index` turned `by` degrees (a multiple of 45) about its own centre. */
export function rotated(index: number, place: AvatarPlace, by: number): AvatarPlace {
  return aboutCentre(index, place, { angle: turned(place.angle, by) });
}

/** The parallelogram mirrored in place; any other piece as it is (it looks the same mirrored). */
export function flipped(index: number, place: AvatarPlace): AvatarPlace {
  if (index !== PARALLELOGRAM) return place;
  return aboutCentre(index, place, { mirrored: !place.mirrored });
}

/** The box round every corner of every piece. */
export function boundsOf(places: readonly AvatarPlace[]): { minX: number; minY: number; maxX: number; maxY: number } {
  const corners = places.flatMap((place, i) => cornersOf(i, place));
  return {
    minX: Math.min(...corners.map(([x]) => x)),
    minY: Math.min(...corners.map(([, y]) => y)),
    maxX: Math.max(...corners.map(([x]) => x)),
    maxY: Math.max(...corners.map(([, y]) => y)),
  };
}

const round4 = (n: number) => {
  const r = Math.round(n * 10_000) / 10_000;
  return Object.is(r, -0) ? 0 : r;
};

/** The figure moved so its box is centred on the frame's centre, as the built-ins are, rounded to 4 places. */
export function centred(places: readonly AvatarPlace[]): AvatarPlace[] {
  const b = boundsOf(places);
  const dx = FRAME_CENTRE - (b.minX + b.maxX) / 2;
  const dy = FRAME_CENTRE - (b.minY + b.maxY) / 2;
  return places.map((p) => ({ x: round4(p.x + dx), y: round4(p.y + dy), angle: normaliseAngle(p.angle), mirrored: p.mirrored }));
}

/** Why a figure cannot be saved: larger than the frame, or a place outside the server's rules. */
export type FigureProblem = "too-big" | "out-of-range";

/** The rounding slack allowed on the frame's size. */
const FRAME_SLACK = 0.01;

/** Whether a figure, once centred, may be saved; null when it may. */
export function figureProblem(places: readonly AvatarPlace[]): FigureProblem | null {
  if (places.length !== PIECES.length) return "out-of-range";
  const b = boundsOf(places);
  if (b.maxX - b.minX > FRAME + FRAME_SLACK || b.maxY - b.minY > FRAME + FRAME_SLACK) return "too-big";
  const ok = places.every((p, i) =>
    p.x >= PLACE_MIN && p.x <= PLACE_MAX && p.y >= PLACE_MIN && p.y <= PLACE_MAX
    && p.angle % 45 === 0 && p.angle > -180 && p.angle <= 180 && (!p.mirrored || i === PARALLELOGRAM));
  return ok ? null : "out-of-range";
}

/** The custom avatar to send, centred and rounded; or why it cannot be. */
export function customAvatar(places: readonly AvatarPlace[], colouring: AvatarColouring): AvatarChoice | FigureProblem {
  const framed = centred(places);
  const problem = figureProblem(framed);
  return problem ?? { kind: "custom", colouring, places: framed };
}

/** A built-in figure's places, in the wire's shape. */
export function placesOfFigure(figure: AvatarFigure): AvatarPlace[] {
  const places: readonly Place[] = FIGURES[figure]?.places ?? [];
  return places.map(([x, y, angle]) => ({ x, y, angle: normaliseAngle(angle), mirrored: false }));
}

/** Where the configurator starts: the avatar shown now, or for an image or none, the slug's figure. */
export function startingFigure(slug: string, avatar: AvatarChoice | null | undefined): { places: AvatarPlace[]; colouring: AvatarColouring } {
  if (avatar?.kind === "custom") return { places: avatar.places.map((p) => ({ ...p })), colouring: avatar.colouring };
  if (avatar?.kind === "figure") return { places: placesOfFigure(avatar.figure), colouring: avatar.colouring };
  const face = workspaceFace(slug);
  return { places: placesOfFigure(face.figure), colouring: face.colouring };
}

/** Whether two convex outlines cross by more than the slack (separating axes). */
function crosses(a: readonly Point[], b: readonly Point[]): boolean {
  for (const poly of [a, b]) {
    for (let i = 0; i < poly.length; i++) {
      const p = poly[i];
      const q = poly[(i + 1) % poly.length];
      if (!p || !q) continue;
      const nx = q[1] - p[1];
      const ny = p[0] - q[0];
      const len = Math.hypot(nx, ny) || 1;
      const project = (pts: readonly Point[]) => pts.map(([x, y]) => (x * nx + y * ny) / len);
      const pa = project(a);
      const pb = project(b);
      const overlap = Math.min(Math.max(...pa), Math.max(...pb)) - Math.max(Math.min(...pa), Math.min(...pb));
      if (overlap <= OVERLAP_SLACK) return false;
    }
  }
  return true;
}

/** The pairs of pieces that overlap, by index, each pair once. */
export function overlaps(places: readonly AvatarPlace[]): [number, number][] {
  const corners = places.map((place, i) => cornersOf(i, place));
  const pairs: [number, number][] = [];
  for (let i = 0; i < corners.length; i++) {
    for (let j = i + 1; j < corners.length; j++) {
      const a = corners[i];
      const b = corners[j];
      if (a && b && crosses(a, b)) pairs.push([i, j]);
    }
  }
  return pairs;
}
