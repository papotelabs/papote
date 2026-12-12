// A drawn row's text in pieces (wiki: Log widget, "Links" and "Find and filter"): the ANSI
// segments cut again where a link, a find match or a filter match starts or ends, and grouped by
// link, so a link that spans two colours is one element. A program's OSC 8 link counts under the
// same rule as a URL in the text, and wins over a link found in the same place. Pure.

import type { Segment, Sgr } from "./ansi";
import { detectLinks, logUrlOf, type LinkSpan } from "./links";

/** A highlight: the current find match, another find match, or the filter's text. */
export type Mark = "current" | "find" | "filter";

export interface Piece {
  text: string;
  style: Sgr;
  mark: Mark | null;
}

/** A run of pieces, inside one link or none. */
export interface Run {
  link: LinkSpan | null;
  pieces: Piece[];
}

export interface Range {
  from: number;
  to: number;
}

const RANK: Record<Mark, number> = { current: 3, find: 2, filter: 1 };

/** The links of a line drawn as `segments`: its OSC 8 links, then the ones found in its text. */
export function linksOf(segments: readonly Segment[]): LinkSpan[] {
  const own: LinkSpan[] = [];
  let at = 0;
  let text = "";
  for (const s of segments) {
    const href = s.link === undefined ? null : logUrlOf(s.link);
    const last = own.at(-1);
    if (href && last?.kind === "url" && last.to === at && last.href === href) last.to += s.text.length;
    else if (href) own.push({ kind: "url", from: at, to: at + s.text.length, href });
    at += s.text.length;
    text += s.text;
  }
  const found = detectLinks(text).filter((l) => !own.some((o) => l.from < o.to && l.to > o.from));
  return [...own, ...found].sort((a, b) => a.from - b.from);
}

/** Every offset a piece starts or ends at: the segments', the links' and the marks', in order. */
function cutPoints(segments: readonly Segment[], links: readonly LinkSpan[], marks: readonly Range[]): number[] {
  const cuts = new Set<number>([0]);
  let length = 0;
  for (const s of segments) {
    length += s.text.length;
    cuts.add(length);
  }
  for (const r of [...links, ...marks]) {
    cuts.add(Math.max(0, Math.min(length, r.from)));
    cuts.add(Math.max(0, Math.min(length, r.to)));
  }
  return [...cuts].sort((a, b) => a - b);
}

/** The strongest mark covering `from` to `to`. */
function markOver(marks: readonly (Range & { mark: Mark })[], from: number, to: number): Mark | null {
  let mark: Mark | null = null;
  for (const m of marks) if (m.from <= from && m.to >= to && (mark === null || RANK[m.mark] > RANK[mark])) mark = m.mark;
  return mark;
}

/** `piece` after the last run when it is in the same link, merged into its last piece when it looks alike. */
function addPiece(runs: Run[], link: LinkSpan | null, piece: Piece): void {
  const last = runs.at(-1);
  if (last?.link !== link) {
    runs.push({ link, pieces: [piece] });
    return;
  }
  const prev = last.pieces.at(-1);
  if (prev?.style === piece.style && prev.mark === piece.mark) prev.text += piece.text;
  else last.pieces.push(piece);
}

/** `segments` cut at `links` and `marks` (each list in order, not overlapping within itself). */
export function decorate(segments: readonly Segment[], links: readonly LinkSpan[], marks: readonly (Range & { mark: Mark })[]): Run[] {
  const points = cutPoints(segments, links, marks);
  const runs: Run[] = [];
  let seg = 0;
  let segStart = 0;
  for (let k = 0; k + 1 < points.length; k += 1) {
    const from = points[k] ?? 0;
    const to = points[k + 1] ?? 0;
    if (to <= from) continue;
    while (seg < segments.length && segStart + (segments[seg]?.text.length ?? 0) <= from) {
      segStart += segments[seg]?.text.length ?? 0;
      seg += 1;
    }
    const s = segments[seg];
    if (!s) break;
    const link = links.find((l) => l.from <= from && l.to >= to) ?? null;
    addPiece(runs, link, { text: s.text.slice(from - segStart, to - segStart), style: s.style, mark: markOver(marks, from, to) });
  }
  return runs;
}
