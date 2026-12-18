// A provider plugin's words by key with named placeholders, and the locale's numbers, plurals,
// times and relative ages. English only until Papote gives plugins catalogues: a locale without
// its own falls back to the plugin's `en`, while numbers, dates and plurals follow the locale.

import { fillerFor, formats, richText, supported, type Child, type RichPart } from "../view/index.js";

/** The keys that have a plural (`<name>.other`), by their name. */
export type PluralKey<K extends string> = K extends `${infer B}.other` ? B : never;

/** The words and formats of one locale: what every provider plugin's `Strings` has. */
export interface CoreStrings<K extends string, F extends string> {
  locale: string;
  t(key: K, vars?: Record<string, string | number>): string;
  /** The sentence `key` as `el` children: each `{name}` of `parts` an element, each of `vars` its text. */
  rich(key: K, parts: Readonly<Record<string, RichPart>>, vars?: Record<string, string | number>): Child[];
  /** A word of a family by its value, or the value itself when the family has none. */
  word(family: F, value: string): string;
  plural(key: PluralKey<K>, count: number, vars?: Record<string, string | number>): string;
  /** A time of day (`16:40`). */
  time(ms: number): string;
  /** How long ago, in words (`3 minutes ago`, `just now`). */
  ago(ms: number, now: number): string;
}

/** What differs between plugins' words. */
export interface StringsOptions {
  /** The characters of an unknown word that become spaces (`word("svc", "partial_outage")`); `["_"]` by default. */
  separators?: readonly string[];
}

/**
 * The words of `locale`: `en` the plugin's English, `catalogues` its other languages by language
 * code (`en` itself last). `en` must have a `justNow` key for `ago`.
 */
export function createStrings<K extends string, F extends string>(
  locale: string,
  en: Readonly<Record<K, string>> & { justNow: string },
  catalogues: Readonly<Record<string, Partial<Record<K, string>>>>,
  options: StringsOptions = {},
): CoreStrings<K, F> {
  const loc = supported(locale);
  const words = { ...en, ...catalogues[loc.split("-")[0] ?? "en"] } as Record<string, string>;
  const separators = options.separators ?? ["_"];
  const number = new Intl.NumberFormat(loc);
  const rules = new Intl.PluralRules(loc);
  const time = new Intl.DateTimeFormat(loc, { hour: "2-digit", minute: "2-digit" });
  const format = (v: string | number) => (typeof v === "number" ? number.format(v) : v);
  const fill = fillerFor(loc);
  const ages = formats(loc);
  return {
    locale: loc,
    t: (key, vars) => fill(words[key] ?? key, vars),
    rich: (key, parts, vars = {}) => {
      const texts = Object.fromEntries(Object.entries(vars).map(([name, v]) => [name, format(v)]));
      return richText(words[key] ?? key, { ...texts, ...parts });
    },
    word: (family, value) => {
      const key = `${family}.${value}`;
      return Object.hasOwn(words, key) ? (words[key] ?? value) : separators.reduce((v, c) => v.replaceAll(c, " "), value);
    },
    plural: (key, count, vars) => {
      const form = `${key}.${rules.select(count)}`;
      const text = form in words ? words[form] : words[`${key}.other`];
      return fill(text ?? key, { count, ...vars });
    },
    time: (ms) => time.format(ms),
    ago: (ms, now) => ages.ago(ms, now, words.justNow ?? ""),
  };
}
