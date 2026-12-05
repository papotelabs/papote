// Catalogues of words by key with named placeholders (wiki: UI component guidelines › Text: i18n).
// Each part of the tab (the frame, each page) keeps its own catalogue and makes its words with
// `catalogue(EN)`, so a page's strings live in the page's own files. English only until Papote
// gives plugins catalogues: a locale without its own falls back to English; numbers in
// placeholders and plural forms follow the view's locale.

/** Fills `{name}` placeholders: a number through `Intl.NumberFormat`, a string as it is. */
export type Vars = Record<string, string | number>;

/** A catalogue's words in one locale. */
export interface Words<K extends string> {
  readonly locale: string;
  /** The words of `key`, filled. */
  t(key: K, vars?: Vars): string;
  /** The plural form of `key` for `count` (`key.one`, `key.other`…), filled with `{count}` and `vars`. */
  plural(key: PluralBase<K>, count: number, vars?: Vars): string;
}

/** The base of a plural key: `files` for `files.one` / `files.other`. */
export type PluralBase<K extends string> = K extends `${infer B}.other` ? B : never;

/** A locale `Intl` knows, else `en`: the locale comes from the shell and is input. */
export function supported(locale: string): string {
  try {
    return Intl.NumberFormat.supportedLocalesOf([locale]).length > 0 ? locale : "en";
  } catch {
    return "en";
  }
}

/**
 * Makes a catalogue from its English words and, later, other languages keyed by language
 * (`{ fr: {...} }`): `const words = catalogue(EN); words("fr-FR").t("title")`.
 */
export function catalogue<K extends string>(en: Record<K, string>, others: Record<string, Record<K, string>> = {}): (locale: string) => Words<K> {
  return (locale) => {
    const loc = supported(locale);
    const language = loc.split("-")[0] ?? "en";
    const text = Object.hasOwn(others, language) ? (others[language] ?? en) : en;
    const number = new Intl.NumberFormat(loc);
    const rules = new Intl.PluralRules(loc);
    const fill = (s: string, vars: Vars = {}) =>
      s.replace(/\{(\w+)\}/g, (all, name: string) => {
        const v = Object.hasOwn(vars, name) ? vars[name] : undefined;
        if (v === undefined) return all;
        return typeof v === "number" ? number.format(v) : v;
      });
    return {
      locale: loc,
      t: (key, vars) => fill(text[key], vars),
      plural: (key, count, vars) => {
        const form = `${key}.${rules.select(count)}` as K;
        const s = Object.hasOwn(text, form) ? text[form] : text[`${key}.other` as K];
        return fill(s, { count, ...vars });
      },
    };
  };
}
