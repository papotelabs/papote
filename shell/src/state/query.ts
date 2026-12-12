// The Marketplace search's text, as the field holds it and as `?q=` carries it (wiki: URL format).
// Pure and dependency-free, so routes.ts and marketplace.ts share the one limit.
//
// The address is not trusted: `?q=` goes through `cleanQuery` like anything typed, and the text is
// only ever matched as plain words (never a pattern) and drawn as text.

/** Longest query read; the rest of a pasted text or a long `?q=` is cut. */
export const MAX_QUERY = 200;
/** Most words kept; more add nothing a person would type. */
export const MAX_WORDS = 12;

/** Control characters, and the bidi controls that would reorder what the field shows. */
const UNSAFE = /[\p{Cc}\u200E\u200F\u202A-\u202E\u2066-\u2069]/gu;
// Without the `u` flag, so it sees code units: a high surrogate with no low one after it, or a low one with no high one before.
const LONE_SURROGATE = /[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/g;

/**
 * The search text a field or an address may hold: at most MAX_QUERY characters and MAX_WORDS
 * words, controls turned into spaces, runs of spaces made one, no leading space. One trailing
 * space is kept, so typing "foo " is not undone while the next word comes.
 */
export function cleanQuery(text: string): string {
  // A cut can split an emoji's surrogate pair; a lone surrogate would make encodeURIComponent throw.
  const flat = text.slice(0, MAX_QUERY).replace(LONE_SURROGATE, "").replace(UNSAFE, " ").replace(/\s+/gu, " ").replace(/^ /, "");
  const words = flat.split(" ");
  const counted = words.filter((w) => w !== "").length;
  if (counted <= MAX_WORDS) return flat;
  return words.filter((w) => w !== "").slice(0, MAX_WORDS).join(" ");
}

/** The `q` an address should carry for this text: the clean text without its edges, or null. */
export function queryParamOf(text: string): string | null {
  const q = cleanQuery(text).trim();
  return q === "" ? null : q;
}
