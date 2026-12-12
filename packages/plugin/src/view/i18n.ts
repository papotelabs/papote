// Words by key with `{name}` placeholders, as every plugin's `strings.ts` needs them (wiki: UI
// component guidelines, Text: i18n). The locale comes from the shell, so it is input: `supported`
// turns one `Intl` does not know into `en`.

/** Values a placeholder takes: a number goes through `Intl.NumberFormat`, a string as it is. */
export type Vars = Record<string, string | number>;

/** A catalogue's words in one locale. */
export interface Words<K extends string> {
  readonly locale: string;
  /** The words of `key`, filled. */
  t(key: K, vars?: Vars): string;
  /** The plural form of `key` for `count` (`key.one`, `key.other`...), filled with `{count}` and `vars`. */
  plural(key: PluralBase<K>, count: number, vars?: Vars): string;
}

/** The base of a plural key: `files` for `files.one` / `files.other`. */
export type PluralBase<K extends string> = K extends `${infer B}.other` ? B : never;

/** `locale` when `Intl` knows it, else `en`. Never throws. */
export function supported(locale: string): string {
  try {
    return Intl.NumberFormat.supportedLocalesOf([locale]).length > 0 ? locale : "en";
  } catch {
    return "en";
  }
}

/** The language of a locale (`fr` for `fr-CA`). */
export function languageOf(locale: string): string {
  return locale.split("-")[0] ?? "en";
}

/**
 * Fills `{name}` placeholders of a text, numbers in `locale`'s digits. A placeholder with no value,
 * or named like an inherited property (`constructor`), stays as written.
 */
export function fillerFor(locale: string): (text: string, vars?: Vars) => string {
  const number = new Intl.NumberFormat(supported(locale));
  return (text, vars = {}) =>
    text.replace(/\{(\w+)\}/g, (all, name: string) => {
      const v = Object.hasOwn(vars, name) ? vars[name] : undefined;
      if (v === undefined) return all;
      return typeof v === "number" ? number.format(v) : v;
    });
}

/** Fills `{name}` placeholders of `text` in `locale`; the one-off form of {@link fillerFor}. */
export function fill(text: string, vars: Vars = {}, locale = "en"): string {
  return fillerFor(locale)(text, vars);
}

/** The key of `base`'s plural form for `count` in `locale`: `files.one`, `files.few`, ... */
export function pluralKey(locale: string, base: string, count: number): string {
  return `${base}.${new Intl.PluralRules(supported(locale)).select(count)}`;
}

/**
 * Makes a catalogue from its English words and, later, other languages keyed by language
 * (`{ fr: {...} }`): `const words = catalogue(EN); words("fr-FR").t("title")`. A language without
 * its own words, or a key it lacks, falls back to English.
 */
export function catalogue<K extends string>(
  en: Record<K, string>,
  others: Readonly<Record<string, Partial<Record<K, string>>>> = {},
): (locale: string) => Words<K> {
  return (locale) => {
    const loc = supported(locale);
    const language = languageOf(loc);
    const text: Record<K, string> = { ...en, ...(Object.hasOwn(others, language) ? others[language] : undefined) };
    const filler = fillerFor(loc);
    const rules = new Intl.PluralRules(loc);
    return {
      locale: loc,
      t: (key, vars) => filler(text[key], vars),
      plural: (key, count, vars) => {
        const form = `${key}.${rules.select(count)}` as K;
        const s = Object.hasOwn(text, form) ? text[form] : text[`${key}.other` as K];
        return filler(s, { count, ...vars });
      },
    };
  };
}
