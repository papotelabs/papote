// The counted and listed words of the plugin pages (Marketplace, store page, add-plugin card,
// unusable notes, links), by key, in one place (the shell has no i18n layer yet: wiki, UI component
// guidelines, "What exists"). A count's two forms are `<base>.one` and `<base>.other`.

import { fill, plural, pluralForm } from "./catalog";

const EN = {
  "plugins.one": "{count} plugin",
  "plugins.other": "{count} plugins",
  "matches.one": "{count} plugin matches",
  "matches.other": "{count} plugins match",
  "tools.one": "{count} tool",
  "tools.other": "{count} tools",
  "toolsChip": "{tools}: {names}{more}",
  "toolsMore": " and {count} more",
  "slotChip": "{count} {word}",
  "slotOf.one": "An entry for {plugin}",
  "slotOf.other": "{count} entries for {plugin}",
  "slotOther.one": "An entry for another plugin",
  "slotOther.other": "{count} entries for another plugin",
  "tile.a": "A {word}",
  "tile.an": "An {word}",
  "tile.many": "{count} {word}",
  "tile.tool.one": "A tool for agents",
  "tile.tool.other": "{count} tools for agents",
  "requiredBy.one": "{names} requires it; remove {names} first.",
  "requiredBy.other": "{names} require it; remove {names} first.",
  "requiredByLinks.one": "{links} requires it; remove {names} first.",
  "requiredByLinks.other": "{links} require it; remove {names} first.",
  "requiredBy.unnamed": "another plugin added here requires it; remove that one first.",
  "cantStart.one": "{name} can't start while it asks for this folder.",
  "cantStart.other": "{name} can't start while it asks for these folders.",
  "requiresWhole.one": "It requires {names}, not yet in {workspace}: adding it adds that one too, with what it asks for.",
  "requiresWhole.other": "It requires {names}, not yet in {workspace}: adding it adds them too, with what they ask for.",
  "list.and": "{head} and {last}",
  "list.or": "{head} or {last}",
  "list.sep": ", ",
  "link.noHandler": "No plugin handles {scheme}: links. {link}",
  "link.add": "Add {list} to open {scheme}: links. {link}",
  "sep.and": " and ",
} as const;

type Key = keyof typeof EN;

export function pcs(key: Key, values?: Record<string, string | number>): string {
  return values ? fill(EN[key], values) : EN[key];
}

const forms = EN as Readonly<Record<string, string>>;

/** "1 plugin", "3 plugins". */
export function pluginsCount(n: number): string {
  return plural(forms, "plugins", n);
}

/** "1 plugin matches", "3 plugins match". */
export function pluginsMatch(n: number): string {
  return plural(forms, "matches", n);
}

/** "1 tool", "3 tools". */
export function toolsCount(n: number): string {
  return plural(forms, "tools", n);
}

/** "A tool for agents", "3 tools for agents". */
export function toolsTile(n: number): string {
  return plural(forms, "tile.tool", n);
}

/** "Demo requires it; remove Demo first." / "A and B require it; remove A and B first." */
export function requiredByLine(count: number, names: string): string {
  return plural(forms, "requiredBy", count, { names });
}

/** "Tool can't start while it asks for this folder." / "… these folders." */
export function cantStartText(name: string, count: number): string {
  return plural(forms, "cantStart", count, { name });
}

/** The add-plugin card's sentence about the plugins it requires. */
export function requiresSentence(count: number, names: string, workspace: string): string {
  return plural(forms, "requiresWhole", count, { names, workspace });
}

/** A slot no table names, by the plugin that offers it: "2 entries for Demo", else "… for another plugin". */
export function slotOfText(count: number, plugin: string | null): string {
  return plugin === null ? plural(forms, "slotOther", count) : plural(forms, "slotOf", count, { plugin });
}

/** "A, B and C" (`and`) or "A, B or C" (`or`); one item alone; none is empty. */
export function joinNames(items: readonly string[], conjunction: "and" | "or"): string {
  if (items.length <= 1) return items[0] ?? "";
  return fill(EN[`list.${conjunction}`], {
    head: items.slice(0, -1).join(EN["list.sep"]),
    last: items.at(-1) ?? "",
  });
}

/** The required-by sentence, unfilled, for a view that draws the names as links at `{links}` and fills `{names}` (RichText). */
export function requiredByLinks(count: number): string {
  return forms[`requiredByLinks.${pluralForm(count)}`] ?? "";
}

/** What goes before item `i` of `total` in an "A, B and C" list a view draws item by item. */
export function nameSeparator(i: number, total: number): string {
  if (i === 0) return "";
  return i === total - 1 ? EN["sep.and"] : EN["list.sep"];
}
