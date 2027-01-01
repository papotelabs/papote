// The words of the library's small controls (Dialog, Link, a rail item's name, the splitter's
// reading), by key: the shell has no i18n layer yet (wiki: UI component guidelines, "How the shell
// does it"); catalog.ts fills them. Nothing is concatenated in a component.

import { fill } from "../../state/catalog";

const EN = {
  "dialog.close": "Close",
  "link.unresolved": "Papote cannot open this link yet",
  "link.outside": "(opens outside Papote)",
  /** A rail item's name when it carries a badge (a count). */
  "rail.badge": "{label}: {badge}",
  /** A tree row's chevron in a table. */
  "table.expand": "Expand",
  "table.collapse": "Collapse",
  /** A spinner with no words of its own, for a screen reader. */
  "spinner.loading": "Loading",
  /** A select whose value is none of its options. */
  "select.choose": "Choose…",
  /** A filter field's clear button. */
  "field.clearSearch": "Clear search",
  /** A select's label drawn inline before its value, in a page toolbar (`Whitespace: All`). */
  "select.inlineLabel": "{label}:",
  /** A list box option's description when it has a toggle (a star): what it does, and its key. */
  "listbox.toggle": "{label}: {key}",
} as const;

export type LibStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values` (numbers in the locale). */
export function lib(key: LibStringKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}

/** `share` (0 to 100) as a percentage in the locale, whole. */
export function percentText(share: number): string {
  return new Intl.NumberFormat(undefined, { style: "unit", unit: "percent", maximumFractionDigits: 0 }).format(share);
}
