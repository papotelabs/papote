// The words a chart writes around its data (its accessible name, the tooltip as spoken), by key:
// the shell has no i18n layer yet (wiki: UI component guidelines, "How the shell does it");
// catalog.ts fills them. Nothing is concatenated in a component.

import { catalogue } from "../../../state/catalog";

const EN = {
  "summary.points.one": "{count} point",
  "summary.points.other": "{count} points",
  "summary.peak": "highest {value}",
  "summary.slice": "{name}: {value}",
  "summary.grid": "{rows} × {cols}",
  /** A slice's value with its share of the whole. */
  "tip.share": "{value} ({share})",
  /** A series' value at a point where it has no sample (`null`). */
  "tip.missing": "no sample",
  /** One row of the tooltip, spoken. */
  "tip.row": "{name} {value}",
  /** The tooltip, spoken: its title, then its rows. */
  "tip.speech": "{title} {rows}",
} as const;

export const charts = catalogue<keyof typeof EN>(EN);

/** `parts` as one list in `locale` ("a, b, c" in English), empty parts left out. */
export function listText(parts: readonly string[], locale: string): string {
  return new Intl.ListFormat(locale, { style: "short", type: "unit" }).format(parts.filter((p) => p !== ""));
}
