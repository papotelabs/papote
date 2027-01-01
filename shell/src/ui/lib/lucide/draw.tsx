// What draws an icon's name inside LucideIcon's <svg>: the shell's own drawing when it holds one
// (at once, the look it has always had), else the Lucide library's (lucide/library.ts, loaded the
// first time), else the placeholder. A drawing is built with createElementNS from its nodes, only
// the SVG shapes and plain attributes: the shell keeps no HTML sink.

import type { JSX } from "solid-js";
import { lucideDrawings, type DrawNode, type IconLibrary } from "./library";

/** The placeholder: a rounded square, so the item keeps its place and reads as "an icon". */
export function Placeholder() {
  return (
    <>
      <rect x="4" y="4" width="16" height="16" rx="3" /><path d="M9 12h6" />
    </>
  );
}

/** A library icon while its chunk loads: nothing yet, in the icon's place. */
export function Pending() {
  return null;
}

/** A Lucide name's shape: lowercase words and digits joined by dashes. */
const NAME = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;
const SHAPES = new Set(["path", "circle", "rect", "line", "polyline", "polygon", "ellipse"]);
const ATTRIBUTE = /^[a-z][a-z0-9-]*$/;
const SVG_NS = "http://www.w3.org/2000/svg";

function element(node: DrawNode): SVGElement | null {
  const [tag, attrs]: readonly [unknown, unknown] = typeof node === "string" ? ["path", { d: node }] : node;
  if (typeof tag !== "string" || !SHAPES.has(tag) || typeof attrs !== "object" || attrs === null) return null;
  const el = document.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs)) if (typeof v === "string" && ATTRIBUTE.test(k) && !k.startsWith("on")) el.setAttribute(k, v);
  return el;
}

/** A component drawing `nodes`, each time it is put in the page. */
export function nodesDrawing(nodes: readonly DrawNode[]): () => JSX.Element {
  return () => nodes.map(element).filter((el): el is SVGElement => el !== null);
}

/** One component per name drawn from the library, so a redraw keeps it. */
const drawn = new Map<string, () => JSX.Element>();
let drawnFrom: IconLibrary | null = null;

function fromLibrary(library: IconLibrary, name: string): (() => JSX.Element) | undefined {
  if (drawnFrom !== library) {
    drawn.clear();
    drawnFrom = library;
  }
  const kept = drawn.get(name);
  if (kept) return kept;
  const nodes = library.drawing(name);
  if (!nodes) return undefined;
  const draw = nodesDrawing(nodes);
  drawn.set(name, draw);
  return draw;
}

/**
 * Whether `name` is drawn: true for `builtIn`'s and the library's, false for a name of another shape,
 * one the library lacks or a library that could not load, undefined while it loads (the load starts).
 * Reads the library: a tracking scope hears it arrive.
 */
export function drawable(name: string, builtIn: (name: string) => unknown): boolean | undefined {
  if (builtIn(name) !== undefined) return true;
  if (name.length > 64 || !NAME.test(name)) return false;
  const library = lucideDrawings.value();
  if (library === null) {
    void lucideDrawings.load();
    return lucideDrawings.failed() ? false : undefined;
  }
  return library.drawing(name) !== undefined;
}

/**
 * What draws `name`: `builtIn`'s drawing, else the library's (Pending while it loads, which a
 * tracking scope redraws when it arrives), else the placeholder.
 */
export function drawingFor(name: string | null | undefined, builtIn: (name: string) => (() => JSX.Element) | undefined): () => JSX.Element {
  if (!name) return Placeholder;
  const own = builtIn(name);
  if (own) return own;
  if (name.length > 64 || !NAME.test(name)) return Placeholder;
  const library = lucideDrawings.value();
  if (library === null) {
    void lucideDrawings.load();
    return lucideDrawings.failed() ? Placeholder : Pending;
  }
  return fromLibrary(library, name) ?? Placeholder;
}
