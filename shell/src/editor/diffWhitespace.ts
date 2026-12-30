// The whitespace option of `ui-diff` (wiki: Diff widget): which lines the
// diff counts as equal. `@codemirror/merge` takes our own diff function (`DiffConfig.override`);
// this one compares the lines as git's `-b`, `-w` and `--ignore-cr-at-eol` do, each line made into
// one character (equal lines, one character) so the library's diff works on those, and the changes
// it finds come back as positions in the real texts. The text shown stays the sides' own.

import { Change, diff } from "@codemirror/merge";
import type { DiffWhitespace } from "@papote/plugin";

/**
 * The diff's settings for `@codemirror/merge` (its own default scan limit is 500), bounded in time:
 * the diff runs on the UI thread, up to 2 MB a side.
 */
export const DIFF_CONFIG = { scanLimit: 2000, timeout: 1000 };

/** What makes two lines equal under `mode`: the line as the option reads it. */
export function normalizeLine(line: string, mode: DiffWhitespace): string {
  const bare = mode === "all" ? line : line.replace(/\r$/, "");
  if (mode === "ignore-change") return bare.replace(/[ \t\f\v]+/g, " ").replace(/ $/, "");
  if (mode === "ignore-all") return bare.replace(/\s+/g, "");
  return bare;
}

/** The start of each line of `text`, then its length: line `i` spans `[starts[i], starts[i + 1])`. */
function lineStarts(text: string): number[] {
  const starts = [0];
  for (let at = text.indexOf("\n"); at >= 0; at = text.indexOf("\n", at + 1)) starts.push(at + 1);
  // A text that ends with a line break has no last line: its end is the last start.
  if (starts.at(-1) !== text.length) starts.push(text.length);
  return starts;
}

/** The characters lines are mapped to: the basic plane without the controls and the surrogates. */
const FIRST = 0x100;
const SURROGATES = 0x800;
const LAST = 0xffff - SURROGATES;

const letter = (id: number): string => String.fromCodePoint(id + FIRST + (id + FIRST >= 0xd800 ? SURROGATES : 0));

/** How long marking the changed words of the runs may take in all, on the UI thread: the runs left over stay whole lines. */
export const WORDS_BUDGET_MS = 500;

/**
 * The differences inside one changed run of whole lines (`run`), in the texts' own positions: what
 * marks the changed words inside the changed lines, as the library's diff does when whitespace
 * counts. A run with lines on one side only is the change itself.
 */
function wordsOf(a: string, b: string, run: Change): Change[] {
  if (run.fromA === run.toA || run.fromB === run.toB) return [run];
  const inner = diff(a.slice(run.fromA, run.toA), b.slice(run.fromB, run.toB), DIFF_CONFIG);
  return inner.length === 0 ? [run] : inner.map((c) => new Change(run.fromA + c.fromA, run.fromA + c.toA, run.fromB + c.fromB, run.fromB + c.toB));
}

/**
 * The changes between `a` and `b` as lines compare under `mode`, in the texts' own positions: the
 * runs of lines that differ, each narrowed to what differs inside it (so a changed line shows its
 * changed words, and no change reaches a line that is equal under `mode`). More different lines
 * than there are characters to stand for them: the library's own diff, with whitespace counting.
 * `now` is the clock the words' time budget is read from.
 */
export function whitespaceChanges(a: string, b: string, mode: DiffWhitespace, now: () => number = () => performance.now()): readonly Change[] {
  const sa = lineStarts(a);
  const sb = lineStarts(b);
  const ids = new Map<string, string>();
  const encode = (text: string, starts: number[]): string | null => {
    let out = "";
    for (let i = 0; i + 1 < starts.length; i += 1) {
      const key = normalizeLine(text.slice(starts[i], starts[i + 1]).replace(/\n$/, ""), mode);
      let c = ids.get(key);
      if (c === undefined) {
        if (ids.size >= LAST - FIRST) return null;
        c = letter(ids.size);
        ids.set(key, c);
      }
      out += c;
    }
    return out;
  };
  const ea = encode(a, sa);
  const eb = ea === null ? null : encode(b, sb);
  if (ea === null || eb === null) return diff(a, b, DIFF_CONFIG);
  const runs = diff(ea, eb, DIFF_CONFIG).map((c) => new Change(sa[c.fromA] ?? a.length, sa[c.toA] ?? a.length, sb[c.fromB] ?? b.length, sb[c.toB] ?? b.length));
  const started = now();
  return runs.flatMap((run) => (now() - started > WORDS_BUDGET_MS ? [run] : wordsOf(a, b, run)));
}

/** The `override` for `DiffConfig`, or undefined when whitespace counts (the library's own diff). */
export function whitespaceOverride(mode: DiffWhitespace | undefined): ((a: string, b: string) => readonly Change[]) | undefined {
  if (mode === undefined || mode === "all") return undefined;
  return (a, b) => whitespaceChanges(a, b, mode);
}
