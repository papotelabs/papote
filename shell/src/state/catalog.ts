// What a string catalogue does with its English (bulkStrings.ts, ui/lib/listStrings.ts) until the
// shell has an i18n layer (wiki: UI component guidelines, "What exists"): fill named placeholders,
// numbers through `Intl`, and pick a count's plural form by the rules of the catalogue's language.
// Nothing is concatenated. Every catalogue is English, so both follow English (CATALOGUE_LOCALE),
// not the system's: on a French system, 0 would be singular and 1000 read "1 000" mid-sentence.

/** The language the catalogues are written in, whose plural and number rules their text needs. */
export const CATALOGUE_LOCALE = "en";

const numbers = new Intl.NumberFormat(CATALOGUE_LOCALE);
const plurals = new Intl.PluralRules(CATALOGUE_LOCALE);
const lists = new Intl.ListFormat(CATALOGUE_LOCALE, { type: "conjunction" });

/** `template` with its `{name}` placeholders filled from `values`; an unknown name stays as written. */
export function fill(template: string, values: Record<string, string | number>): string {
  return template.replace(/\{(\w+)\}/g, (whole, name: string) => {
    const value = values[name];
    if (value === undefined) return whole;
    return typeof value === "number" ? numbers.format(value) : value;
  });
}

/**
 * `items` joined as one phrase ("Files, Git, and Chef") in the catalogue's language, not the
 * browser's: an English sentence with another language's "and" in it reads wrong.
 */
export function listText(items: readonly string[]): string {
  return lists.format(items);
}

/** The plural form a catalogue keeps for `count`: `one` or `other`, as English has. */
export function pluralForm(count: number): "one" | "other" {
  return plurals.select(count) === "one" ? "one" : "other";
}

/** `table[`${base}.one`]` or `table[`${base}.other`]` by `count`'s plural form, filled with `values` and `count`. */
export function plural(
  table: Readonly<Record<string, string>>,
  base: string,
  count: number,
  values: Record<string, string | number> = {},
): string {
  const template = table[`${base}.${pluralForm(count)}`] ?? "";
  return fill(template, { count, ...values });
}

/** What a per-area catalogue offers its components, from its English `table`. */
export interface Catalogue<K extends string> {
  /** The text of `key`, filled with `values`. */
  t: (key: K, values?: Record<string, string | number>) => string;
  /** The text of `base`'s plural form (`<base>.one` / `<base>.other`) for `count`, `{count}` filled too. */
  count: (base: string, count: number, values?: Record<string, string | number>) => string;
  /** The text of `key` cut around its `{slot}`, the rest filled: what goes before and after an element drawn there. */
  around: (key: K, slot: string, values?: Record<string, string | number>) => [string, string];
}

export function catalogue<K extends string>(table: Readonly<Record<K, string>>): Catalogue<K> {
  return {
    t: (key, values = {}) => fill(table[key], values),
    count: (base, count, values = {}) => plural(table, base, count, values),
    around: (key, slot, values = {}) => {
      const [before = "", after = ""] = table[key].split(`{${slot}}`);
      return [fill(before, values), fill(after, values)];
    },
  };
}
