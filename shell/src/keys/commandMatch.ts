// Which commands the palette lists for a query: every word of the query found in the title, the
// group or the id, and for a plugin's command its plugin's name, case and accents ignored. Titles
// that start with the query first, then titles that hold it, then the rest, each in list order. Pure.

import { PAPOTE, type KeyCommandDef } from "./keymap";

/** `s` for matching typed words: accents dropped, lower case. */
export const fold = (s: string): string => s.normalize("NFD").replace(/\p{M}/gu, "").toLocaleLowerCase();

export interface CommandMatch<T> {
  item: T;
  /** Where the query stands in the title, to mark it; null when it matched elsewhere. */
  mark: { start: number; end: number } | null;
}

/** Titles that start with the query come first, then those that hold it, then the rest. */
function rankOf(at: number): number {
  if (at === 0) return 0;
  return at > 0 ? 1 : 2;
}

export function matchCommands<T extends { def: KeyCommandDef }>(items: readonly T[], query: string): CommandMatch<T>[] {
  const q = fold(query.trim());
  const listed = items.filter((c) => c.def.palette);
  if (q === "") return listed.map((item) => ({ item, mark: null }));
  const words = q.split(/\s+/).filter((w) => w !== "");
  const ranked: { rank: number; index: number; match: CommandMatch<T> }[] = [];
  listed.forEach((item, index) => {
    const d = item.def;
    const title = fold(d.title);
    // The shell's own commands show no owner in the palette, so "Papote" finds none of them
    // (nor does "te" find them all): their title, group and id alone. A plugin's shows its name.
    const whose = d.owner === PAPOTE ? [fold(d.id)] : [fold(d.ownerName), fold(`${d.owner}.${d.id}`)];
    const hay = [title, fold(d.group ?? ""), ...whose].join(" ");
    if (!words.every((w) => hay.includes(w))) return;
    const at = title.indexOf(q);
    // Folding keeps the length of most titles; when it does not, no mark rather than a wrong one.
    const mark = at >= 0 && title.length === d.title.length ? { start: at, end: at + q.length } : null;
    ranked.push({ rank: rankOf(at), index, match: { item, mark } });
  });
  ranked.sort((a, b) => a.rank - b.rank || a.index - b.index);
  return ranked.map((r) => r.match);
}
