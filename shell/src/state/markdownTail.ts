// Incremental parsing of a streaming text: each re-parse tokenizes only the tail of the text and
// reuses the previous parse's top-level mdast nodes that the new text can no longer change.
//
// Why it is safe: a top-level block that ends before a blank line, and is neither a list nor a
// footnote definition, cannot be extended by text that starts at column 0 after that blank line
// (a list could take a later item, a footnote definition a later paragraph). The only
// document-wide dependency of micromark is the set of defined labels, so a text that may hold a
// definition (`]:`) is always parsed whole. markdown.ts's `tame` works per line and per
// paragraph, and the check that the text before the split is unchanged guards it anyway.
// The result is the same tree as a full parse; any doubt falls back to a full parse.

import type { Parent, Root, RootContent } from "mdast";

type Point = NonNullable<Root["position"]>["start"];

export interface MarkdownTree {
  tamed: string;
  root: Root;
}

/** What a streaming surface keeps between two parses of a growing text. */
export interface MarkdownStream {
  tree: MarkdownTree | null;
}

const BLANK_LINE = /(?:\r\n|\r(?!\n)|\n)[ \t]*(?:\r\n|\r|\n)/;
const FENCE_OPENING = /^ {0,3}(```|~~~)/;

type Positioned = RootContent & { position: NonNullable<RootContent["position"]> };

function isPositioned(node: RootContent): node is Positioned {
  const p = node.position;
  return p !== undefined && typeof p.start.offset === "number" && typeof p.end.offset === "number";
}

/**
 * Whether `node` is an indented code block. micromark looks past the blank lines that follow one
 * (`\tcode\n\n- ` ends in a paragraph, not an empty list item), so what comes after is not independent.
 */
function isIndentedCode(node: Positioned, text: string): boolean {
  if (node.type !== "code") return false;
  const offset = node.position.start.offset ?? 0;
  const lineStart = Math.max(text.lastIndexOf("\n", offset - 1), text.lastIndexOf("\r", offset - 1)) + 1;
  return !FENCE_OPENING.test(text.slice(lineStart, offset + 3));
}

/** Whether `children[i]` may start a fresh parse: closed block before it, blank line between, column 0. */
function startsFreshBlock(children: readonly RootContent[], i: number, previousText: string): boolean {
  const prev = children[i - 1];
  const cur = children[i];
  if (prev === undefined || cur === undefined || !isPositioned(prev) || !isPositioned(cur)) return false;
  if (prev.type === "list" || prev.type === "footnoteDefinition" || isIndentedCode(prev, previousText)) return false;
  const start = cur.position.start;
  const first = previousText[start.offset ?? 0];
  if (start.column !== 1 || first === " " || first === "\t") return false;
  const gapStart = prev.position.end.offset ?? 0;
  if (gapStart >= (start.offset ?? 0)) return false;
  return BLANK_LINE.test(previousText.slice(gapStart, start.offset));
}

/** The last top-level child that may start a fresh parse, as its index, or -1. */
function splitIndex(previous: MarkdownTree): number {
  const { children } = previous.root;
  for (let i = children.length - 1; i >= 1; i--) {
    if (startsFreshBlock(children, i, previous.tamed)) return i;
  }
  return -1;
}

/** Moves every position of `tree` (all nodes, no recursion) as if its text started at `line`, `offset`. */
function shiftPositions(tree: Root, lineShift: number, offsetShift: number): void {
  const seen = new Set<Point>();
  const move = (point: Point): void => {
    if (seen.has(point)) return;
    seen.add(point);
    point.line += lineShift;
    if (point.offset !== undefined) point.offset += offsetShift;
  };
  const pending: Array<Root | RootContent> = [tree];
  for (let node = pending.pop(); node !== undefined; node = pending.pop()) {
    if (node.position) {
      move(node.position.start);
      move(node.position.end);
    }
    const children = (node as Partial<Parent>).children;
    if (children) for (const child of children) pending.push(child);
  }
}

/**
 * The tree of `tamed`, parsed by `parse`. With the tree of an earlier, shorter state of the same
 * stream, only the text from the last safe split is parsed; otherwise the whole text.
 */
export function parseTree(tamed: string, previous: MarkdownTree | null, parse: (text: string) => Root): MarkdownTree {
  const whole = (): MarkdownTree => ({ tamed, root: parse(tamed) });
  if (previous === null || tamed.includes("]:") || previous.tamed.includes("]:")) return whole();
  const i = splitIndex(previous);
  const cur = previous.root.children[i];
  const rootStart = previous.root.position?.start;
  if (i < 0 || cur === undefined || !isPositioned(cur) || rootStart === undefined) return whole();
  const split = cur.position.start.offset ?? 0;
  if (!tamed.startsWith(previous.tamed.slice(0, split))) return whole();

  const tail = parse(tamed.slice(split));
  if (!tail.position) return whole();
  shiftPositions(tail, cur.position.start.line - 1, split);
  const root: Root = {
    type: "root",
    children: [...previous.root.children.slice(0, i), ...tail.children],
    position: { start: rootStart, end: tail.position.end },
  };
  return { tamed, root };
}
