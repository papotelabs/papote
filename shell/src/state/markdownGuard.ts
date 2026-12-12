// A guard for the Markdown parser's worst case that no marker run shows: a `]` with no `[` before
// it. The parser looks back over everything read so far in the paragraph for each such `]`, so
// 6,000 of them took 3.7 s and 20,000 (a store page's whole text) about 40 s. A document of
// balanced brackets, which every real link is, costs nothing extra. Pure.

/** Most `]` with no `[` open before them kept in one paragraph; each further one is escaped (`\]`), so it reads as the character. */
export const MAX_STRAY_CLOSERS = 50;

/** Whether a line break at `at` ends a paragraph: the next line is blank (spaces and tabs only). */
function blankLineAfter(text: string, at: number): boolean {
  let i = at + 1;
  while (text[i] === " " || text[i] === "\t") i += 1;
  return i >= text.length || text[i] === "\n" || text[i] === "\r";
}

/**
 * `text` with the `]` past the first MAX_STRAY_CLOSERS of a paragraph that have no open `[` escaped.
 * Backslash-escaped brackets are not counted; a blank line starts a new paragraph. Linear.
 */
export function limitStrayClosers(text: string): string {
  if (!text.includes("]")) return text;
  const parts: string[] = [];
  let from = 0;
  let depth = 0;
  let strays = 0;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (c === "\\") i += 1;
    else if (c === "[") depth += 1;
    else if (c === "]") {
      if (depth > 0) depth -= 1;
      else if (++strays > MAX_STRAY_CLOSERS) {
        parts.push(text.slice(from, i), "\\");
        from = i;
      }
    } else if (c === "\n" && blankLineAfter(text, i)) {
      depth = 0;
      strays = 0;
    }
  }
  if (from === 0) return text;
  parts.push(text.slice(from));
  return parts.join("");
}
