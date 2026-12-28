// Guards for the Markdown parser's worst cases that no marker run shows, each one pass over the
// text before the parser sees it. Pure.
//
// - A `]` with no `[` before it: the parser looks back over everything read so far in the
//   paragraph for each such `]`, so 6,000 of them took 3.7 s and 20,000 (a store page's whole
//   text) about 40 s. A document of balanced brackets, which every real link is, costs nothing extra.
// - An HTML comment, instruction, declaration or CDATA opener (`<!--`, `<?`, `<!x`, `<![CDATA[`)
//   never ended in its paragraph: the parser reads each one to the paragraph's end before it gives
//   up, so 4,000 `<!--` took 5 s and 8,000 took 17 s. One that starts inside an earlier one of its
//   kind would fail as that one did, or sit inside it: past a few, its `<` is masked for the parser
//   and given back in the tree it makes (markdown.ts), so what is shown is the text as written.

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

/** Most HTML openers kept in one paragraph that start inside an earlier one of their kind; each further one's `<` is masked (HTML_MASK). */
export const MAX_NESTED_OPENERS = 8;

/**
 * What a masked opener's `<` is written as: one character, as `<` is, and punctuation, as `<` is
 * (so emphasis around it reads the same), that starts no HTML. unmaskHtml writes it back as `<`
 * in the parsed tree, so a code span, an HTML node or a link shows the text as written. A text
 * that holds it already gets `&lt;` instead, which reads as `<` among words and in links.
 */
export const HTML_MASK = "\uFE64";

/**
 * The HTML the parser reads up to an end it may never find: what ends each, and how far past the
 * `<` that end may start (`<!-->` is a whole comment, `<?>` no instruction).
 */
const OPENERS = [
  { end: "-->", from: 2 }, // <!--
  { end: "]]>", from: 9 }, // <![CDATA[
  { end: ">", from: 3 }, // <! and a letter: a declaration
  { end: "?>", from: 2 }, // <?
] as const;

/**
 * What may come before an HTML block's opener on its line: up to 3 spaces, and quote or list
 * markers (`> `, `- `, `1. `) each followed by up to 3 more. An opener there starts a block, which
 * ends a paragraph and is read once to its end, so it is never masked. Each marker is one that
 * also ends a paragraph: `2. ` does not, and an opener after it is read among the words.
 */
const BLOCK_START = /^ {0,3}(?:(?:> ?|[-*+] {1,4}|1[.)] {1,4}) {0,3})*$/;
/** Longest start of a line BLOCK_START is tried on; past it the opener is read among words. */
const MAX_BLOCK_START = 40;

/** Which of OPENERS starts at the `<` at `at`, as its index, or -1. */
function openerAt(text: string, at: number): number {
  if (text.startsWith("<!--", at)) return 0;
  if (text.startsWith("<![CDATA[", at)) return 1;
  if (text[at + 1] === "!" && /[A-Za-z]/.test(text[at + 2] ?? "")) return 2;
  return text[at + 1] === "?" ? 3 : -1;
}

/** Whether the character at `at` ends a line: `\n`, or a `\r` not followed by one. */
function lineEnd(text: string, at: number): boolean {
  return text[at] === "\n" || (text[at] === "\r" && text[at + 1] !== "\n");
}

/**
 * `text` with each HTML opener (`<!--`, `<![CDATA[`, `<!x`, `<?`) that starts before the end of an
 * earlier one of its kind in its paragraph, past the first MAX_NESTED_OPENERS, masked: its `<`
 * written HTML_MASK. Such an opener sits inside that earlier one when it ends, or fails as it did
 * (its own end can come no sooner), so it reads as the same text either way, and unmaskHtml gives
 * its `<` back. Each other opener's span ends before the next one starts: the parser reads every
 * character a bounded number of times. An opener that starts a line's block is never masked. A
 * paragraph is what lies between blank lines (lines of spaces and tabs, after `\n`, `\r\n` or
 * `\r`), at least the parser's own. Linear: the next end of each kind is searched from where the
 * last search stopped.
 */
export function limitOpenHtml(text: string): string {
  if (!text.includes("<")) return text;
  const mask = text.includes(HTML_MASK) ? "&lt;" : HTML_MASK;
  const parts: string[] = [];
  let from = 0;
  let nested = 0;
  let lineStart = 0;
  /** Per kind: where the span of its last opener read ends (exclusive), and the next end found. */
  const spanEnd = OPENERS.map(() => -1);
  const nextEnd = OPENERS.map(() => -2);
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    // A backslash escapes the character after it, unless that ends the line (a hard break).
    if (c === "\\" && !lineEnd(text, i + 1)) i += 1;
    else if (lineEnd(text, i)) {
      lineStart = i + 1;
      if (blankLineAfter(text, i)) {
        spanEnd.fill(-1);
        nested = 0;
      }
    } else if (c === "<") {
      const k = openerAt(text, i);
      const kind = OPENERS[k];
      if (kind === undefined) continue;
      if (i < (spanEnd[k] ?? -1)) {
        if (++nested > MAX_NESTED_OPENERS && !startsBlock(text, lineStart, i)) {
          parts.push(text.slice(from, i), mask);
          from = i + 1;
        }
        continue;
      }
      let end = nextEnd[k] ?? -1;
      if (end !== -1 && end < i + kind.from) {
        end = text.indexOf(kind.end, i + kind.from);
        nextEnd[k] = end;
      }
      spanEnd[k] = end === -1 ? text.length : end + kind.end.length;
    }
  }
  if (from === 0) return text;
  parts.push(text.slice(from));
  return parts.join("");
}

/** Whether the opener at `at` starts an HTML block: only spaces and markers before it on its line. */
function startsBlock(text: string, lineStart: number, at: number): boolean {
  return at - lineStart <= MAX_BLOCK_START && BLOCK_START.test(text.slice(lineStart, at));
}

/**
 * Writes each HTML_MASK in the strings of a parsed tree (`value`, `url`, `title`, `alt`, a label…)
 * back as `<`, in place; nothing when no opener was masked (`tamed` holds no mask, or `written`
 * held one already, and the mask is its own). Iterative: a tree may be deep.
 */
export function unmaskHtml(root: object, written: string, tamed: string): void {
  if (!tamed.includes(HTML_MASK) || written.includes(HTML_MASK)) return;
  const pending: unknown[] = [root];
  for (let node = pending.pop(); node !== undefined; node = pending.pop()) {
    if (typeof node !== "object" || node === null) continue;
    const fields = node as Record<string, unknown>;
    for (const [key, value] of Object.entries(fields)) {
      if (typeof value === "string") {
        if (key !== "type" && value.includes(HTML_MASK)) fields[key] = value.replaceAll(HTML_MASK, "<");
      } else if (key === "children" && Array.isArray(value)) {
        for (const child of value as unknown[]) pending.push(child);
      }
    }
  }
}

/** `tamed` with each mask written back as `<`, as unmaskHtml writes the tree. */
export function unmaskedText(written: string, tamed: string): string {
  return !tamed.includes(HTML_MASK) || written.includes(HTML_MASK) ? tamed : tamed.replaceAll(HTML_MASK, "<");
}
