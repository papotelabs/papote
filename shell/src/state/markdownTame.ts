// What only a hostile author writes, cut down before the Markdown parser sees the text (`tame`).

import { limitOpenHtml, limitStrayClosers } from "./markdownGuard";

/** Longest store-page text read; the rest is cut (the manifest's own limit is 20,000). */
export const MAX_MARKDOWN = 20_000;
/** Most container markers (`>`, `-`, `1.`) read at the start of one line. */
export const MAX_MARKERS = 12;
/** Widest leading indentation read, in columns. */
export const MAX_INDENT = 40;
/** Longest run of `*` or `_` read. */
export const MAX_RUN = 24;

/** One container marker at the start of what is left of a line, with the spaces after it. */
const MARKER = new RegExp(
  [
    String.raw`^[ \t]{0,3}`,
    ["(?:>", String.raw`[-*+](?=[ \t]|$)`, String.raw`\d{1,9}[.)](?=[ \t]|$))`].join("|"),
    String.raw`[ \t]*`,
  ].join(""),
);

/**
 * The text with what only a hostile author writes cut down, before the parser sees it: the
 * parser is quadratic or worse on a line of thousands of nested markers (`> - > - …`), on very
 * deep indentation and on runs of thousands of `*`, and the page would freeze for seconds to
 * minutes. Nothing a real description uses is touched. `max`: the length kept. A `]` with no `[`
 * before it, and an HTML comment, instruction, declaration or CDATA opener inside an earlier one,
 * which the parser pays for in the whole paragraph, are escaped or masked past the first few
 * (markdownGuard.ts; markdown.ts writes a mask back as `<` in the parsed tree).
 */
export function tame(text: string, max: number = MAX_MARKDOWN): string {
  return limitOpenHtml(limitStrayClosers(text.slice(0, max)))
    .split("\n")
    .map((line) => {
      let rest = line;
      // Leading indentation, tabs as 4 columns.
      const indent = /^[ \t]*/.exec(rest)?.[0] ?? "";
      const columns = indent.length + 3 * (indent.split("\t").length - 1);
      if (columns > MAX_INDENT) rest = " ".repeat(MAX_INDENT) + rest.slice(indent.length);
      // Container markers past MAX_MARKERS are dropped; the line's text stays.
      let kept = "";
      for (let n = 0; ; n++) {
        const m = MARKER.exec(rest);
        if (!m || m[0] === "") break;
        if (n < MAX_MARKERS) kept += m[0];
        rest = rest.slice(m[0].length);
      }
      return kept + rest;
    })
    .join("\n")
    .replace(/\*{25,}|_{25,}/g, (run) => run.slice(0, MAX_RUN));
}
