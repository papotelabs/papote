// What a string catalogue does with its English (bulkStrings.ts, ui/lib/listStrings.ts) until the
// shell has an i18n layer (wiki: UI component guidelines, "What exists"): fill named placeholders,
// numbers through `Intl`, and pick a count's plural form by the locale's rules. Nothing is
// concatenated.

/** `template` with its `{name}` placeholders filled from `values`; an unknown name stays as written. */
export function fill(template: string, values: Record<string, string | number>): string {
  return template.replace(/\{(\w+)\}/g, (whole, name: string) => {
    const value = values[name];
    if (value === undefined) return whole;
    return typeof value === "number" ? new Intl.NumberFormat().format(value) : value;
  });
}

/** The plural form a catalogue keeps for `count`: `one` or `other`, as English has. */
export function pluralForm(count: number): "one" | "other" {
  return new Intl.PluralRules().select(count) === "one" ? "one" : "other";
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
