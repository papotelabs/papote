// How narrow a column of a Markdown table may get (ui/lib/MarkdownTree.tsx's MdTable). Left to
// itself, a browser shrinks every column to its longest word before the table scrolls sideways,
// so a column of sentences reads one word a line. Each column gets a least width from its longest
// cell instead (`columnMinWidths`), and a table too wide for its place scrolls in its box. Pure.

import { inlineText } from "./markdownHtml";
import type { MdInline } from "./markdownNodes";

/** The least width of a column of long text, in characters: its cells wrap from there. */
export const MAX_COLUMN_CH = 24;
/** A cell's inline padding (MD_TH's and MD_TD's `px-2`) in `ch`: the least width is the cell's box, padding included. */
export const CELL_PAD_CH = 2;

/** The longest line of `text`, in characters, counted no further than `cap`. */
function longestLine(text: string, cap: number): number {
  let longest = 0;
  for (const line of text.split("\n")) {
    longest = Math.max(longest, line.trim().length);
    if (longest >= cap) return cap;
  }
  return longest;
}

/**
 * The least inline size of each column of a table, in `ch`: its longest cell's text (the header's
 * too), at most MAX_COLUMN_CH, plus the cell's padding; 0 for a column that holds no text, which
 * takes no minimum. `head`: the header row's cells, none for a table without one; `rows`: the others.
 */
export function columnMinWidths(head: readonly MdInline[][], rows: readonly (readonly MdInline[][])[]): number[] {
  const longest: number[] = [];
  const read = (row: readonly MdInline[][]) => {
    row.forEach((cell, i) => {
      const seen = longest[i] ?? 0;
      longest[i] = seen >= MAX_COLUMN_CH ? seen : Math.max(seen, longestLine(inlineText(cell), MAX_COLUMN_CH));
    });
  };
  read(head);
  for (const row of rows) read(row);
  return longest.map((chars) => (chars === 0 ? 0 : chars + CELL_PAD_CH));
}
