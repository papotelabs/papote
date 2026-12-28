// A code block's text as it was written. markdown.ts tames a text before the parser reads it
// (`tame`: a long run of `*` or `_`, a deep indentation, a line's markers past the cap, stray `]`,
// an HTML opener inside another),
// so a code block's parsed `value` can differ from its source. Taming keeps every line on its
// line, so the lines a block spans are read again from the text as written. Pure.

/** The lines of one text as written and as tamed, one for one. */
export interface SourceLines {
  written: string[];
  tamed: string[];
}

/** The line breaks the parser counts. */
const EOL = /\r\n|\n|\r/;

/** A tab stop's width in columns: a tab ends at the next multiple of it, as CommonMark has it. */
const TAB = 4;

/** Both texts by line; null when taming changed nothing, or (never expected) moved a line. */
export function sourceLines(written: string, tamed: string): SourceLines | null {
  if (written === tamed) return null;
  const lines = { written: written.split(EOL), tamed: tamed.split(EOL) };
  return lines.written.length === lines.tamed.length ? lines : null;
}

/**
 * Where a line's parsed text starts in its line: after `chars` characters, and, when that falls
 * inside a tab (the last of them), `spaces` columns before the tab's end.
 */
interface Cut {
  chars: number;
  spaces: number;
}

/**
 * Where `parsed` starts in its `tamed` line. It is the line's end, after the quote and list
 * markers and the block's indentation; when the indentation ends inside a tab, the parser writes
 * the tab's columns it kept as spaces, so `parsed` is those spaces and what follows the tab.
 * Null when it is neither.
 */
function cutOf(tamed: string, parsed: string): Cut | null {
  if (tamed.endsWith(parsed)) return { chars: tamed.length - parsed.length, spaces: 0 };
  for (let spaces = 1; spaces < TAB && parsed[spaces - 1] === " "; spaces++) {
    const rest = parsed.slice(spaces);
    if (tamed.endsWith(`\t${rest}`)) return { chars: tamed.length - rest.length, spaces };
  }
  return null;
}

/**
 * The line as `written`, from where `cut` falls in its `tamed` line; undefined when the cut has
 * no place in it. What is left out is most often written as it was read: the cut is after as many
 * characters. Else taming made a deep indentation of tabs and spaces a run of spaces, and the cut,
 * inside it, is as many columns into the indentation as written, a tab ending at its tab stop;
 * the columns kept of a tab cut in two are spaces, as the parser writes them.
 */
function writtenFrom(written: string, tamed: string, cut: Cut): string | undefined {
  if (written.startsWith(tamed.slice(0, cut.chars))) return " ".repeat(cut.spaces) + written.slice(cut.chars);
  const indent = /^ */.exec(tamed)?.[0].length ?? 0;
  if (cut.spaces > 0 || cut.chars > indent) return undefined;
  let column = 0;
  let at = 0;
  while (column < cut.chars) {
    const char = written[at];
    if (char === " ") column += 1;
    else if (char === "\t") column += TAB - (column % TAB);
    else return undefined;
    at += 1;
  }
  return " ".repeat(column - cut.chars) + written.slice(at);
}

/**
 * A code block's text as written, or undefined when `value` is it already.
 * `value`: the block's text as parsed from the tamed text; `startLine`, `endLine`: the lines the
 * block spans there, from 1. Each line of `value` is the end of its tamed line, after the quote
 * and list markers and the block's own indentation: the same start is left out of the line as
 * written, counted in columns where tabs indent it (`cutOf`, `writtenFrom`). A line whose start
 * cannot be placed in the line as written (never expected) stays as parsed.
 */
export function codeSource(value: string, startLine: number, endLine: number, lines: SourceLines): string | undefined {
  if (value === "") return undefined;
  // The lines at even places, their line breaks at odd ones.
  const parts = value.split(/(\r\n|\n|\r)/);
  const count = (parts.length + 1) / 2;
  // An indented block is code from its first line on; a fenced one spans its opening fence too.
  const first = startLine - 1 + (endLine - startLine + 1 === count ? 0 : 1);
  for (let k = 0; k < count; k++) {
    const parsed = parts[2 * k] ?? "";
    const tamed = lines.tamed[first + k];
    const written = lines.written[first + k];
    if (tamed === undefined || written === undefined || tamed === written) continue;
    const cut = cutOf(tamed, parsed);
    const line = cut === null ? undefined : writtenFrom(written, tamed, cut);
    if (line !== undefined) parts[2 * k] = line;
  }
  const source = parts.join("");
  return source === value ? undefined : source;
}
