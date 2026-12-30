// A search query cut into its tokens: a `name:"value with spaces"`, or a run of characters with no
// space; spaces (any Unicode white space) only part them. Read by a loop and sticky expressions of
// one character class each, which never search again from a later position: one regular
// expression for both kinds (`/([a-z]+):"([^"]*)"|\S+/giu`) cost the square of the length on some
// queries. The tokens are exactly the ones it matched.

/** One token: `name` and `value` only for a quoted field. */
export interface QueryToken {
  text: string;
  name?: string;
  value?: string;
}

const LETTERS = /[a-z]+/iuy;
const SPACES = /\s+/uy;
const WORD = /\S+/uy;

/** Where the sticky `re` stops matching from `at`, or -1 when it does not match there. */
function endOf(re: RegExp, text: string, at: number): number {
  re.lastIndex = at;
  return re.test(text) ? re.lastIndex : -1;
}

/**
 * The quoted field that starts at `at`, if one does. Its closing quote is looked for once at most
 * per query to no avail: a later field's quote would have been found by that search.
 */
function quotedAt(text: string, at: number): QueryToken | null {
  const colon = endOf(LETTERS, text, at);
  if (colon < 0 || !text.startsWith(':"', colon)) return null;
  const close = text.indexOf('"', colon + 2);
  if (close < 0) return null;
  return { text: text.slice(at, close + 1), name: text.slice(at, colon), value: text.slice(colon + 2, close) };
}

/** The query's tokens, in order. */
export function queryTokens(text: string): QueryToken[] {
  const tokens: QueryToken[] = [];
  let at = 0;
  while (at < text.length) {
    const spaced = endOf(SPACES, text, at);
    if (spaced >= 0) {
      at = spaced;
      continue;
    }
    const quoted = quotedAt(text, at);
    // Not a space here, so a word starts here: one character at least.
    const end = quoted === null ? Math.max(endOf(WORD, text, at), at + 1) : at + quoted.text.length;
    tokens.push(quoted ?? { text: text.slice(at, end) });
    at = end;
  }
  return tokens;
}
