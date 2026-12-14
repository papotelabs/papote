// A code block's text as it was written. markdown.ts tames a text before the parser reads it
// (`tame`: a long run of `*` or `_`, a deep indentation, a line's markers past the cap, stray `]`),
// so a code block's parsed `value` can differ from its source. Taming keeps every line on its
// line, so the lines a block spans are read again from the text as written. Pure.

/** The lines of one text as written and as tamed, one for one. */
export interface SourceLines {
  written: string[];
  tamed: string[];
}

/** The line breaks the parser counts. */
const EOL = /\r\n|\n|\r/;

/** Both texts by line; null when taming changed nothing, or (never expected) moved a line. */
export function sourceLines(written: string, tamed: string): SourceLines | null {
  if (written === tamed) return null;
  const lines = { written: written.split(EOL), tamed: tamed.split(EOL) };
  return lines.written.length === lines.tamed.length ? lines : null;
}

/**
 * A code block's text as written, or undefined when `value` is it already.
 * `value`: the block's text as parsed from the tamed text; `startLine`, `endLine`: the lines the
 * block spans there, from 1. Each line of `value` is the end of its tamed line, after the quote
 * and list markers and the block's own indentation: as many characters are left out at the start
 * of the line as written. A line that is not the end of its tamed line (a tab the parser cut in
 * two) stays as parsed.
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
    if (tamed === undefined || written === undefined || tamed === written || !tamed.endsWith(parsed)) continue;
    parts[2 * k] = written.slice(tamed.length - parsed.length);
  }
  const source = parts.join("");
  return source === value ? undefined : source;
}
