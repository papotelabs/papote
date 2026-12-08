// What the person draws on a capture (wiki: Screenshot plugin, "Behaviour"): pen strokes,
// rectangles, ellipses, arrows and texts, kept as a list in the order drawn and painted in that
// order; Undo takes the last one off. Pure but for `paint`, which takes a 2D context.

import type { Point } from "./area";

/** What the person draws with: a freehand pen, a shape from corner to corner, or a text. */
export type Tool = "pen" | "rectangle" | "ellipse" | "arrow" | "text";

/** The tools in the order the modal shows them, with their Lucide icons. */
export const TOOLS: readonly { tool: Tool; icon: string }[] = [
  { tool: "pen", icon: "pencil" },
  { tool: "rectangle", icon: "square" },
  { tool: "ellipse", icon: "circle" },
  { tool: "arrow", icon: "move-up-right" },
  { tool: "text", icon: "type" },
];

/** The colours, loud on a dark page and on a light one; the same four for every tool. */
export type Pen = "red" | "yellow" | "green" | "blue";
export const PENS: readonly { pen: Pen; color: string }[] = [
  { pen: "red", color: "#ff3b30" },
  { pen: "yellow", color: "#ffcc00" },
  { pen: "green", color: "#34c759" },
  { pen: "blue", color: "#0a84ff" },
];

/** A line drawn freehand, in the picture's own pixels. */
export interface Stroke {
  kind: "stroke";
  color: string;
  /** In the picture's pixels, so it is as thick on a dense screen as on any other. */
  width: number;
  /** Appended in place while it is drawn (`extend`); never changed once kept. */
  points: Point[];
}

/** A rectangle's or an ellipse's outline between opposite corners, or an arrow from tail to head. */
export interface Shape {
  kind: "rectangle" | "ellipse" | "arrow";
  color: string;
  width: number;
  from: Point;
  to: Point;
}

/** One line of text whose top-left corner is `at`. */
export interface Text {
  kind: "text";
  color: string;
  /** The font size, in the picture's pixels. */
  size: number;
  at: Point;
  text: string;
}

export type Annotation = Stroke | Shape | Text;

/** The line's thickness in CSS pixels, for the pen and the shapes; times the picture's density. */
export const PEN_WIDTH = 4;
/** The text's size in CSS pixels; times the picture's density. */
export const TEXT_SIZE = 18;
/** A shape dragged shorter than this, in CSS pixels, is a click or a slip: it adds nothing. */
export const MIN_SHAPE_LENGTH = 6;

/** The annotation a press at `point` starts, which `extend` grows as the pointer moves. */
export function begin(tool: Exclude<Tool, "text">, color: string, width: number, point: Point): Stroke | Shape {
  if (tool === "pen") return { kind: "stroke", color, width, points: [point] };
  return { kind: tool, color, width, from: point, to: point };
}

/**
 * `annotation` with the pointer now at `point`: a stroke gains it, a shape's far end moves there.
 * A stroke's points are appended in place, the stroke object new (the drawing redraws): a long
 * stroke costs each move one point, not a copy of all of them.
 */
export function extend(annotation: Stroke | Shape, point: Point): Stroke | Shape {
  if (annotation.kind === "stroke") {
    annotation.points.push(point);
    return { ...annotation };
  }
  return { ...annotation, to: point };
}

/**
 * Whether a finished annotation is kept: a click is a dot for the pen, a shape dragged less than
 * `minLength` picture pixels is too small to see, an empty text is nothing.
 */
export function isWorthKeeping(annotation: Annotation, minLength: number): boolean {
  switch (annotation.kind) {
    case "stroke":
      return annotation.points.length > 0;
    case "text":
      return annotation.text.trim() !== "";
    default:
      return Math.hypot(annotation.to.x - annotation.from.x, annotation.to.y - annotation.from.y) >= minLength;
  }
}

/** `list` with `annotation` added last when it is worth keeping, else `list` itself. */
export function keep(list: readonly Annotation[], annotation: Annotation, minLength: number): readonly Annotation[] {
  return isWorthKeeping(annotation, minLength) ? [...list, annotation] : list;
}

/** Undo: `list` without its last annotation, whatever its kind. */
export function undo(list: readonly Annotation[]): readonly Annotation[] {
  return list.length === 0 ? list : list.slice(0, -1);
}

/** A halo that stands out from `color`: dark around a light colour, light around a dark one. */
export function haloFor(color: string): string {
  const hex = /^#([0-9a-f]{6})$/i.exec(color)?.[1];
  if (hex === undefined) return "#000";
  const channel = (offset: number) => Number.parseInt(hex.slice(offset, offset + 2), 16);
  const luminance = 0.299 * channel(0) + 0.587 * channel(2) + 0.114 * channel(4);
  return luminance > 140 ? "rgb(0 0 0 / 0.85)" : "rgb(255 255 255 / 0.9)";
}

/** The font of a text of `size` picture pixels: bold. */
export function fontFor(size: number): string {
  return `bold ${String(size)}px sans-serif`;
}

/** An arrowhead's wings: this many line widths long, at this angle from the shaft. */
const HEAD_LENGTH_IN_WIDTHS = 4;
const HEAD_ANGLE = Math.PI / 6;

/** The two wing ends of an arrow's head at `to`, coming from `from`. */
export function arrowWings(from: Point, to: Point, width: number): [Point, Point] {
  const heading = Math.atan2(to.y - from.y, to.x - from.x);
  const wing = width * HEAD_LENGTH_IN_WIDTHS;
  const end = (side: number): Point => {
    const angle = heading + Math.PI + side * HEAD_ANGLE;
    return { x: to.x + wing * Math.cos(angle), y: to.y + wing * Math.sin(angle) };
  };
  return [end(-1), end(1)];
}

/** What `paint` needs of a 2D context: a test passes a recorder. */
export type Paintable = Pick<
  CanvasRenderingContext2D,
  | "drawImage" | "beginPath" | "moveTo" | "lineTo" | "rect" | "ellipse" | "stroke" | "strokeText" | "fillText"
  | "strokeStyle" | "fillStyle" | "lineWidth" | "lineCap" | "lineJoin" | "font" | "textBaseline"
>;

function paintStroke(c: Paintable, stroke: Stroke): void {
  const [first, ...rest] = stroke.points;
  if (first === undefined) return;
  c.strokeStyle = stroke.color;
  c.lineWidth = stroke.width;
  c.beginPath();
  c.moveTo(first.x, first.y);
  // A single point, a click, is a dot: a line to itself, with round caps.
  for (const p of rest.length === 0 ? [first] : rest) c.lineTo(p.x, p.y);
  c.stroke();
}

function paintShape(c: Paintable, shape: Shape): void {
  const { from, to } = shape;
  c.strokeStyle = shape.color;
  c.lineWidth = shape.width;
  c.beginPath();
  if (shape.kind === "rectangle") {
    c.rect(Math.min(from.x, to.x), Math.min(from.y, to.y), Math.abs(to.x - from.x), Math.abs(to.y - from.y));
  } else if (shape.kind === "ellipse") {
    c.ellipse((from.x + to.x) / 2, (from.y + to.y) / 2, Math.abs(to.x - from.x) / 2, Math.abs(to.y - from.y) / 2, 0, 0, 2 * Math.PI);
  } else {
    c.moveTo(from.x, from.y);
    c.lineTo(to.x, to.y);
    for (const wing of arrowWings(from, to, shape.width)) {
      c.moveTo(to.x, to.y);
      c.lineTo(wing.x, wing.y);
    }
  }
  c.stroke();
}

function paintText(c: Paintable, text: Text): void {
  c.font = fontFor(text.size);
  c.textBaseline = "top";
  // The halo first, so the colour's own shape stays whole on top of it.
  c.lineWidth = text.size / 4;
  c.strokeStyle = haloFor(text.color);
  c.strokeText(text.text, text.at.x, text.at.y);
  c.fillStyle = text.color;
  c.fillText(text.text, text.at.x, text.at.y);
}

/** The picture, then every annotation over it, in the order drawn. */
export function paint(c: Paintable, picture: CanvasImageSource, annotations: readonly Annotation[]): void {
  c.drawImage(picture, 0, 0);
  c.lineCap = "round";
  c.lineJoin = "round";
  for (const a of annotations) {
    if (a.kind === "stroke") paintStroke(c, a);
    else if (a.kind === "text") paintText(c, a);
    else paintShape(c, a);
  }
}
