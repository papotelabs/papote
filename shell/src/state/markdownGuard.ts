// Guards for the Markdown parser's worst cases that no marker run shows.
//
// - A `]` with no `[` before it: the parser looks back over everything read so far in the
//   paragraph for each such `]`, so 6,000 of them took 3.7 s and 20,000 (a store page's whole
//   text) about 40 s. A document of balanced brackets, which every real link is, costs nothing
//   extra. Escaped in the text before the parser reads it (limitStrayClosers). Pure.
// - An HTML comment, CDATA, declaration or instruction opener (`<!--`, `<![CDATA[`, `<!x`, `<?`)
//   never ended: the parser reads each one to the end of its text before it gives up, so 4,000
//   `<!--` in a paragraph took 5 s and 8,000 took 17 s. Refused in the parser itself, once one of
//   its kind ran to that end (htmlTextOnce): the text is not changed.

import { htmlText } from "micromark-core-commonmark";
import type { Options } from "mdast-util-from-markdown";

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

type Extension = NonNullable<Options["extensions"]>[number];
type Tokenizer = typeof htmlText.tokenize;
type Context = ThisParameterType<Tokenizer>;
type Effects = Parameters<Tokenizer>[0];
type State = Parameters<Tokenizer>[1];
type Code = Parameters<State>[0];

/** The character codes micromark gives for `<`, `!`, `-`, `[` and `?`. */
const LESS_THAN = 60;
const BANG = 33;
const DASH = 45;
const LEFT_BRACKET = 91;
const QUESTION = 63;

/** The kinds of HTML the parser reads to the end of its text when no end follows. */
const COMMENT = 0;
const CDATA = 1;
const DECLARATION = 2;
const INSTRUCTION = 3;

/** Per text the parser reads (its tokenizer), per kind: where the first opener that ran to the text's end starts. */
const ranOut = new WeakMap<Context, number[]>();

const isAsciiAlpha = (code: Code): boolean => code !== null && ((code >= 65 && code <= 90) || (code >= 97 && code <= 122));

/** The kind an opener is, from the code after `<!`: `-` a comment, `[` CDATA, a letter a declaration; -1 for none. */
const kindAfterBang = (code: Code): number => (code === DASH ? COMMENT : code === LEFT_BRACKET ? CDATA : isAsciiAlpha(code) ? DECLARATION : -1);

/**
 * micromark's own `htmlText`, with one shortcut: an opener of a kind is refused at once when an
 * earlier one of its kind in the same text ran to the text's end. Exact: past its opener, each
 * kind looks for the first `-->`, `]]>`, `>` or `?>` (`<!-->`, `<!--->` count theirs from the
 * `<!--`'s dashes) and fails only at the text's end; a later opener starts past the earlier one's,
 * so whatever end it could find, the earlier one would have found first. A tag is not tracked.
 */
function tokenizeOnce(this: Context, effects: Effects, ok: State, nok: State): State {
  // `this` is the tokenizer of the text being read: one per paragraph, heading or table cell.
  const at = this.now().offset;
  let kind = -1;
  let state = htmlText.tokenize.call(this, effects, ok, (code) => {
    if (code === null && kind !== -1) {
      const firsts = ranOut.get(this) ?? [];
      ranOut.set(this, firsts);
      firsts[kind] = Math.min(firsts[kind] ?? at, at);
    }
    return nok(code);
  });
  const refused = (): boolean => {
    const first = kind === -1 ? undefined : ranOut.get(this)?.[kind];
    return first !== undefined && at >= first;
  };
  let read = 0;
  // Each code is handed to the original as it comes, until the kind is known (after `<?` or `<!x`).
  const step = (code: Code): State | undefined => {
    read += 1;
    if (read === 2 && code === QUESTION) kind = INSTRUCTION;
    else if (read === 3) kind = kindAfterBang(code);
    if (refused()) return nok(code);
    const next = state(code);
    if (next === undefined || !(read === 1 || (read === 2 && code === BANG))) return next;
    state = next;
    return step;
  };
  return step;
}

/**
 * A micromark extension with `htmlText` in place of the parser's own, refusing an opener that
 * cannot end (tokenizeOnce), so a flood of them is read in linear time. Every parse uses it.
 */
export const htmlTextOnce: Extension = {
  disable: { null: ["htmlText"] },
  text: { [LESS_THAN]: { name: "htmlTextOnce", tokenize: tokenizeOnce, add: "after" } },
};
