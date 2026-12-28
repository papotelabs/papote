// What an editable grid says: its live region, its outline's word, its handle's and grip's names, its keys
// note (wiki: Dashboard plugin, "Dragging: a shell widget"; the mockup's dashboard-edit page). The
// English is kept here, behind one function, until the shell has an i18n layer (wiki: UI
// component guidelines, 1).

import type { Spot } from "./gridGeometry";

const TEXT = {
  columns: { one: "{n} column", other: "{n} columns" },
  rows: { one: "{n} row", other: "{n} rows" },
  fit: "fits its content",
  movePicked: "{label} picked up: column {column}, row {row}, {wide} wide.",
  moveAt: "{label}: column {column}, row {row}, {wide} wide.",
  moveRefused: "{label}: column {column}, row {row}, {wide} wide: outside the grid, cannot drop here.",
  moveDropped: "{label} moved to column {column}, row {row}.",
  moveCancelled: "Move cancelled. {label} stays at column {column}, row {row}.",
  resizePicked: "{label} picked up to resize: {wide} wide, {high} high.",
  resizeAt: "{label}: {wide} wide, {high} high.",
  resizeRefused: "{label}: {wide} wide, {high} high: too large, cannot drop here.",
  resizeDropped: "{label} resized to {wide} wide, {high} high.",
  resizeCancelled: "Resize cancelled. {label} stays {wide} wide, {high} high.",
  outlineMove: "Drop here · column {column}, row {row}",
  outlineResize: "{wide} × {high}",
  outlineResizeFit: "{wide}, fits its content",
  outlineOutside: "Outside the grid · not here",
  outlineTooLarge: "Too large · not here",
  handle: "Move {label}",
  handleTitle: "Drag to move, or press Space or Enter to pick it up",
  grip: "Resize {label}: drag, or press Space then the arrows",
  gripTitle: "Drag to resize",
  keysMove: "{label} picked up · arrows move one cell · Space or Enter drops · Esc cancels",
  keysResize: "Resizing {label} · arrows change the size · Space or Enter drops · Esc cancels",
} as const;

type Key = Exclude<keyof typeof TEXT, "columns" | "rows">;

const rules = new Map<string, Intl.PluralRules>();
function pluralOf(n: number, locale: string): "one" | "other" {
  let r = rules.get(locale);
  if (!r) {
    r = new Intl.PluralRules(locale);
    rules.set(locale, r);
  }
  return r.select(n) === "one" ? "one" : "other";
}

/** The text of `key` with its `{name}`s filled; a missing value stays as written. */
export function gridSay(key: Key, values: Record<string, string | number> = {}): string {
  return TEXT[key].replace(/\{(\w+)\}/g, (all, name: string) => (name in values ? String(values[name]) : all));
}

/** `2 columns`, `1 row`, `fits its content`: a count with its plural form. */
function count(kind: "columns" | "rows", n: number, locale: string): string {
  return TEXT[kind][pluralOf(n, locale)].replace("{n}", new Intl.NumberFormat(locale).format(n));
}

/** The values a spot's sentences take: its place, `wide` and `high` in words. */
export function spotWords(label: string, spot: Spot, locale = "en"): Record<string, string | number> {
  const fmt = new Intl.NumberFormat(locale);
  return {
    label,
    column: fmt.format(spot.column),
    row: fmt.format(spot.row),
    columns: fmt.format(spot.columns),
    rows: spot.fit ? TEXT.fit : fmt.format(spot.rows),
    wide: count("columns", spot.columns, locale),
    high: spot.fit ? TEXT.fit : count("rows", spot.rows, locale),
  };
}

/**
 * The outline's word, with its mark (never colour alone): where a move would drop the cell, the
 * size a resize would give it, or why it cannot go there.
 */
export function outlineWord(mode: "move" | "resize", spot: Spot, fits: boolean, locale = "en"): string {
  if (!fits) return `✕ ${gridSay(mode === "move" ? "outlineOutside" : "outlineTooLarge")}`;
  const w = spotWords("", spot, locale);
  if (mode === "move") return `✓ ${gridSay("outlineMove", w)}`;
  return `✓ ${gridSay(spot.fit ? "outlineResizeFit" : "outlineResize", w)}`;
}
