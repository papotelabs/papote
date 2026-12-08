// What the Git family reads from a view's props, and its arithmetic: the commits of a list, the
// lanes of its graph, the runs of a blame and the conflicts of a file with the text a set of choices
// makes. Pure: the drawing is in CommitList.tsx, Blame.tsx and Conflict.tsx.

import {
  GIT_MAX_BLAME_LINES,
  GIT_MAX_COMMITS,
  GIT_MAX_CONFLICTS,
  GIT_MAX_REFS,
  type BlameRow,
  type CommitRef,
  type CommitRefKind,
  type CommitRow,
  type ConflictChoice,
  type Tone,
} from "@papote/plugin";
import { isMoment } from "../meters/timeModel";

const TONES: ReadonlySet<unknown> = new Set<Tone>(["neutral", "primary", "success", "warning", "danger"]);
const REF_KINDS: ReadonlySet<unknown> = new Set<CommitRefKind>(["head", "branch", "remote", "tag"]);

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
const text = (v: unknown, max = 2000): string => (typeof v === "string" ? v.slice(0, max) : "");
/** A time in milliseconds `Date` can hold; none for anything else (a time in nanoseconds would throw when drawn). */
const moment = (v: unknown): number | undefined => (isMoment(v) ? v : undefined);
const toneOf = (v: unknown): Tone | undefined => (TONES.has(v) ? (v as Tone) : undefined);

/** The first characters of a hash, as git shortens it. */
export function shortHash(hash: string): string {
  return hash.slice(0, 7);
}

function refsOf(value: unknown): CommitRef[] {
  if (!Array.isArray(value)) return [];
  const out: CommitRef[] = [];
  for (const r of value) {
    if (out.length >= GIT_MAX_REFS) break;
    if (!isRecord(r)) continue;
    const name = text(r.name, 200);
    if (name === "") continue;
    out.push({ name, kind: REF_KINDS.has(r.kind) ? (r.kind as CommitRefKind) : "branch" });
  }
  return out;
}

/** A list's `commits`: the rows with a text `hash`, at most {@link GIT_MAX_COMMITS}; others are left out. */
export function commitsOf(value: unknown): CommitRow[] {
  if (!Array.isArray(value)) return [];
  const out: CommitRow[] = [];
  const seen = new Set<string>();
  for (const c of value) {
    if (out.length >= GIT_MAX_COMMITS) break;
    if (!isRecord(c)) continue;
    const hash = text(c.hash, 128);
    if (hash === "" || seen.has(hash)) continue;
    seen.add(hash);
    out.push({
      hash,
      parents: Array.isArray(c.parents) ? c.parents.filter((p): p is string => typeof p === "string").slice(0, 16) : [],
      subject: text(c.subject, 1000),
      author: text(c.author, 200) || undefined,
      at: moment(c.at),
      refs: refsOf(c.refs),
      tone: toneOf(c.tone),
    });
  }
  return out;
}

/** The graph's cells of one row, lanes counted from 0 at the start. */
export interface GraphRow {
  /** The lane the commit stands in. */
  lane: number;
  /** The lanes the row crosses: a line from its top to its bottom. */
  through: number[];
  /** Lanes whose line ends at this commit from above (a branch joining it). The commit's own lane is among them unless it starts a line. */
  incoming: number[];
  /** Lanes the commit's line goes down to: its parents'. */
  outgoing: number[];
  /** How many lanes the row needs (the most any part of it uses, plus one). */
  width: number;
}

/**
 * Lays out the lanes of `commits` (newest first, a parent after its children). A lane holds the
 * hash it waits for: a commit takes the first lane waiting for it (others waiting for it end
 * there), its first parent continues that lane, the other parents wait in a lane that already waits
 * for them or a free one. Time in the commits times the lanes: each row looks through the lanes.
 */
export function graphLayout(commits: readonly CommitRow[]): GraphRow[] {
  const lanes: (string | null)[] = [];
  const rows: GraphRow[] = [];
  const freeLane = (): number => {
    const free = lanes.indexOf(null);
    if (free >= 0) return free;
    lanes.push(null);
    return lanes.length - 1;
  };
  for (const c of commits) {
    const waiting = lanes.flatMap((h, i) => (h === c.hash ? [i] : []));
    const lane = waiting[0] ?? freeLane();
    const involved = new Set<number>([lane, ...waiting]);
    const through = lanes.flatMap((h, i) => (h !== null && !involved.has(i) ? [i] : []));
    const incoming = waiting;
    for (const i of waiting) lanes[i] = null;
    const outgoing: number[] = [];
    const parents = c.parents ?? [];
    parents.forEach((p, n) => {
      const existing = lanes.indexOf(p);
      if (existing >= 0) {
        outgoing.push(existing);
        return;
      }
      const target = n === 0 ? lane : freeLane();
      lanes[target] = p;
      outgoing.push(target);
    });
    const used = [lane, ...through, ...incoming, ...outgoing];
    rows.push({ lane, through, incoming, outgoing, width: Math.max(...used) + 1 });
    while (lanes.length > 0 && lanes.at(-1) === null) lanes.pop();
  }
  return rows;
}

/** The most lanes any row of `rows` needs. */
export function graphWidth(rows: readonly GraphRow[]): number {
  return rows.reduce((m, r) => Math.max(m, r.width), 1);
}

/** A blame's `rows`: well-formed, in line order, none overlapping the one before. */
export function blameRowsOf(value: unknown): BlameRow[] {
  if (!Array.isArray(value)) return [];
  const rows: BlameRow[] = [];
  for (const r of value) {
    if (!isRecord(r)) continue;
    const { from, to } = r;
    if (typeof from !== "number" || typeof to !== "number" || !Number.isInteger(from) || !Number.isInteger(to) || from < 1 || to < from) continue;
    rows.push({
      from,
      to,
      hash: text(r.hash, 128),
      author: text(r.author, 200) || undefined,
      at: moment(r.at),
      summary: text(r.summary, 1000) || undefined,
      tone: toneOf(r.tone),
    });
  }
  rows.sort((a, b) => a.from - b.from);
  const out: BlameRow[] = [];
  for (const r of rows) {
    const last = out.at(-1);
    if (last && r.from <= last.to) continue;
    out.push(r);
  }
  return out;
}

/** One line of a blame: its text and the run it belongs to; `first` when it starts the run. */
export interface BlameLine {
  number: number;
  text: string;
  row: BlameRow | null;
  first: boolean;
}

/** The lines of `source` (at most {@link GIT_MAX_BLAME_LINES}) with their runs, and how many were cut. */
export function blameLines(source: string, rows: readonly BlameRow[]): { lines: BlameLine[]; cut: number } {
  const all = source === "" ? [] : source.replace(/\r?\n$/, "").split("\n");
  const shown = all.slice(0, GIT_MAX_BLAME_LINES);
  let at = 0;
  const lines = shown.map((line, i): BlameLine => {
    const number = i + 1;
    while (at < rows.length && (rows[at]?.to ?? 0) < number) at += 1;
    const row = rows[at];
    const inside = row !== undefined && row.from <= number;
    return { number, text: line.replace(/\r$/, ""), row: inside ? row : null, first: inside && row.from === number };
  });
  return { lines, cut: all.length - shown.length };
}

/** A piece of a file with conflicts: lines that stay, or one conflict. Lines keep their own `\r`. */
export type ConflictPart =
  | { kind: "text"; lines: string[] }
  | { kind: "conflict"; ours: string[]; base: string[] | null; theirs: string[]; oursName: string; theirsName: string; baseName: string; marker: { start: string; base: string | null; middle: string; end: string } };

const START = /^<{7}(?: (.*))?\r?$/;
const BASE = /^\|{7}(?: (.*))?\r?$/;
const MIDDLE = /^={7}\r?$/;
const END = /^>{7}(?: (.*))?\r?$/;

/**
 * Splits a file's text into its plain parts and its conflicts. A marker without its partners (a
 * `<<<<<<<` never closed, a lone `=======`) is plain text; a conflict beyond
 * {@link GIT_MAX_CONFLICTS} stays plain too. Joining the parts back with {@link joinConflicts}
 * and no choice gives the text again, byte for byte.
 */
export function parseConflicts(source: string): ConflictPart[] {
  const lines = source.split("\n");
  const parts: ConflictPart[] = [];
  let plain: string[] = [];
  let conflicts = 0;
  const flush = () => {
    if (plain.length > 0) parts.push({ kind: "text", lines: plain });
    plain = [];
  };
  // Each line but the last ends with the "\n" the split took off; `joinConflicts` puts it back.
  let i = 0;
  while (i < lines.length) {
    const line = lines[i] ?? "";
    const start = START.exec(line);
    if (start && conflicts < GIT_MAX_CONFLICTS) {
      const found = conflictAt(lines, i, start[1] ?? "");
      if (found) {
        flush();
        parts.push(found.part);
        conflicts += 1;
        i = found.next;
        continue;
      }
    }
    plain.push(line);
    i += 1;
  }
  flush();
  return parts;
}

function conflictAt(lines: readonly string[], from: number, oursName: string): { part: ConflictPart; next: number } | null {
  const ours: string[] = [];
  const base: string[] = [];
  const theirs: string[] = [];
  const sides = { ours, base, theirs };
  let phase: keyof typeof sides = "ours";
  let baseName = "";
  let baseMarker: string | null = null;
  let hasBase = false;
  let middle = "";
  for (let i = from + 1; i < lines.length; i += 1) {
    const line = lines[i] ?? "";
    if (phase === "ours" && BASE.test(line)) {
      phase = "base";
      baseMarker = line;
      hasBase = true;
      baseName = BASE.exec(line)?.[1] ?? "";
    } else if (phase !== "theirs" && MIDDLE.test(line)) {
      phase = "theirs";
      middle = line;
    } else if (phase === "theirs" && END.test(line)) {
      const part: ConflictPart = {
        kind: "conflict",
        ours,
        base: hasBase ? base : null,
        theirs,
        oursName,
        theirsName: END.exec(line)?.[1] ?? "",
        baseName,
        marker: { start: lines[from] ?? "", base: baseMarker, middle, end: line },
      };
      return { part, next: i + 1 };
    } else if (START.test(line)) {
      return null;
    } else {
      sides[phase].push(line);
    }
  }
  return null;
}

/** How many conflicts `parts` holds. */
export function conflictCount(parts: readonly ConflictPart[]): number {
  return parts.reduce((n, p) => n + (p.kind === "conflict" ? 1 : 0), 0);
}

/**
 * The file `parts` make, a conflict taking its choice (by its index among the conflicts) or, with
 * none, its markers and both sides as they were.
 */
export function joinConflicts(parts: readonly ConflictPart[], choices: ReadonlyMap<number, ConflictChoice>): string {
  const out: string[] = [];
  let n = 0;
  for (const part of parts) {
    if (part.kind === "text") {
      out.push(...part.lines);
      continue;
    }
    const choice = choices.get(n);
    n += 1;
    if (choice === "ours") out.push(...part.ours);
    else if (choice === "theirs") out.push(...part.theirs);
    else if (choice === "both") out.push(...part.ours, ...part.theirs);
    else {
      out.push(part.marker.start, ...part.ours);
      if (part.marker.base !== null) out.push(part.marker.base, ...(part.base ?? []));
      out.push(part.marker.middle, ...part.theirs, part.marker.end);
    }
  }
  return out.join("\n");
}
