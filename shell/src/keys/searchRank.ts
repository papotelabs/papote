// How well a title matches what the person typed, the same for every kind of result: the header
// search ranks its "Best match" by this, never by the scores plugins give (one plugin's 0.9 says
// nothing against another's). Case and accents are ignored. Pure.

import { fold } from "./commandMatch";

/** A matched part of a text, as UTF-16 offsets: `start` included, `end` excluded. */
export interface Mark {
  start: number;
  end: number;
}

/** The title is the query. */
export const RANK_EXACT = 0;
/** The title starts with the query. */
export const RANK_PREFIX = 1;
/** A word of the title starts with the query. */
export const RANK_WORD = 2;
/** The query is inside the title, or every word of it is. */
export const RANK_INSIDE = 3;
/** The title does not hold the query: it matched elsewhere (a path, a message, a description). */
export const RANK_ELSEWHERE = 4;

export interface TitleMatch {
  rank: number;
  /** Where the query stands in the title; null when it does not, or folding changed the length. */
  mark: Mark | null;
}

/** Whether the character before `at` ends a word (`foo-bar`, `foo bar`, `fooBar`, `foo.rs`). */
function wordStartAt(title: string, folded: string, at: number): boolean {
  if (at === 0) return true;
  const before = folded.charAt(at - 1);
  if (!/[\p{L}\p{N}]/u.test(before)) return true;
  // camelCase: a capital after a small letter starts a word.
  const raw = title.charAt(at);
  return title.length === folded.length && raw !== raw.toLocaleLowerCase() && /\p{Ll}/u.test(title.charAt(at - 1));
}

/** The first place `q` starts a word of `folded`; -1 when none. */
function wordStart(title: string, folded: string, q: string): number {
  let at = folded.indexOf(q);
  while (at >= 0) {
    if (wordStartAt(title, folded, at)) return at;
    at = folded.indexOf(q, at + 1);
  }
  return -1;
}

/** Where `query` first stands in `text`, case and accents ignored; null when it does not, or folding changed the length. */
export function firstMark(text: string, query: string): Mark | null {
  const q = fold(query.trim());
  const folded = fold(text);
  if (q === "" || folded.length !== text.length) return null;
  const at = folded.indexOf(q);
  return at < 0 ? null : { start: at, end: at + q.length };
}

/** How `title` matches `query`; a blank query matches nothing (`RANK_ELSEWHERE`). */
export function titleRank(title: string, query: string): TitleMatch {
  const q = fold(query.trim());
  if (q === "") return { rank: RANK_ELSEWHERE, mark: null };
  const folded = fold(title);
  const same = folded.length === title.length;
  const markAt = (at: number): Mark | null => (same ? { start: at, end: at + q.length } : null);
  if (folded === q) return { rank: RANK_EXACT, mark: markAt(0) };
  if (folded.startsWith(q)) return { rank: RANK_PREFIX, mark: markAt(0) };
  const word = wordStart(title, folded, q);
  if (word >= 0) return { rank: RANK_WORD, mark: markAt(word) };
  const inside = folded.indexOf(q);
  if (inside >= 0) return { rank: RANK_INSIDE, mark: markAt(inside) };
  const words = q.split(/\s+/).filter((w) => w !== "");
  if (words.length > 1 && words.every((w) => folded.includes(w))) return { rank: RANK_INSIDE, mark: null };
  return { rank: RANK_ELSEWHERE, mark: null };
}
