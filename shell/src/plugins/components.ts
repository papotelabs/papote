// How the shell reads a view's design props. The component list itself (tags, props, events)
// is the plugin contract's, in @papote/plugin (packages/plugin/src/components.ts): the tree
// checks records against it, RemoteNodes.tsx draws each tag.

import { MAX_GRID_COLUMNS, MAX_GRID_ROW, MAX_GRID_ROWS, MAX_TABLE_COLUMNS, TONES, type Gap, type Justify, type TabMark, type Tone } from "@papote/plugin";

export { ANCHOR_PATTERN, COMPONENTS, SHARED_PROPS, componentSpec, isKeepName, isSharedProp, sharedPropFault, takesProp, type ComponentSpec } from "@papote/plugin";

/** A tone prop as a known tone, `neutral` for anything else. */
export function toneOf(value: unknown): Tone {
  return typeof value === "string" && (TONES as readonly string[]).includes(value) ? (value as Tone) : "neutral";
}

/** A step of the spacing scale, `gap="0"` to `gap="6"`; `fallback` for anything else. */
export function gapStepOf(value: unknown, fallback: Gap = 2): Gap {
  return stepOf(value) ?? fallback;
}

/** An inset (`pad`, `padInline`, `padBlock`) as a step of the scale; none for anything else. */
export function padStepOf(value: unknown): Gap | undefined {
  return stepOf(value);
}

/** A prop as a number: a number as it is, a non-blank string by `Number`; NaN for anything else. */
function numeric(value: unknown): number {
  if (typeof value === "number") return value;
  // `Number("")` and `Number(" ")` are 0: an empty prop is no number, not 0.
  return typeof value === "string" && value.trim() !== "" ? Number(value) : Number.NaN;
}

function stepOf(value: unknown): Gap | undefined {
  const n = numeric(value);
  return Number.isInteger(n) && n >= 0 && n <= 6 ? (n as Gap) : undefined;
}

/** A row's `justify`: `start`, `between` or `end`; none (the start) for anything else. */
export function justifyOf(value: unknown): Justify | undefined {
  return value === "start" || value === "between" || value === "end" ? value : undefined;
}

/** A prop as text, `""` when it is not one. */
export function textOf(value: unknown): string {
  if (typeof value === "string") return value;
  return typeof value === "number" ? String(value) : "";
}

/** The height a text area may ask for, in lines. */
export const TEXT_AREA_ROWS = { min: 1, max: 20, fallback: 3 } as const;

/** A height in lines, within {@link TEXT_AREA_ROWS}. */
export function rowsOf(value: unknown): number {
  const n = numeric(value);
  return Number.isInteger(n) ? Math.min(TEXT_AREA_ROWS.max, Math.max(TEXT_AREA_ROWS.min, n)) : TEXT_AREA_ROWS.fallback;
}

/** The bounds of a `ui-chip`'s `maxWidth` and `minWidth`, in rem. */
export const CHIP_MAX_WIDTH = { min: 4, max: 40 } as const;

/** A chip's widest, in rem: a finite number within {@link CHIP_MAX_WIDTH}; anything else is none. */
export function chipMaxWidthOf(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) && value >= CHIP_MAX_WIDTH.min && value <= CHIP_MAX_WIDTH.max ? value : undefined;
}

/** A chip's narrowest, in rem: the same bounds as its widest ({@link chipMaxWidthOf}). */
export function chipMinWidthOf(value: unknown): number | undefined {
  return chipMaxWidthOf(value);
}

/** The bounds of a `ui-popover`'s `width`, in rem. */
export const POPOVER_WIDTH = { min: 10, max: 40 } as const;

/** A popover's width, in rem: a finite number within {@link POPOVER_WIDTH}; anything else is none (it sizes to its content). */
export function popoverWidthOf(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) && value >= POPOVER_WIDTH.min && value <= POPOVER_WIDTH.max ? value : undefined;
}

/** A popover's `compactWidth`: `fill` (the window's width less its margins at compact size); anything else is none. */
export function compactWidthOf(value: unknown): "fill" | undefined {
  return value === "fill" ? "fill" : undefined;
}

/** At most this many options of a radio group or a list box are drawn: neither is a long list. */
export const MAX_CHOICES = 500;

/** A radio group's or list box's option as the shell draws it. */
export interface DrawnChoice {
  value: string;
  label: string;
  detail: string | undefined;
  badge: string | undefined;
  badgeTone: Tone | undefined;
  icon: string | undefined;
  disabled: boolean;
  /** A list box's: muted text at the row's end, and the key of the group it is listed under. */
  trailing: string | undefined;
  group: string | undefined;
  /** A list box's: the toggle button at the row's end (a star), when it has a label. */
  toggle: DrawnToggle | undefined;
}

/** A list box option's toggle as the shell draws it. */
export interface DrawnToggle {
  label: string;
  pressed: boolean;
  icon: string;
}

/** An option's `toggle`: none without a non-empty `label`; `star` when no icon is named. */
export function choiceToggleOf(value: unknown): DrawnToggle | undefined {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return undefined;
  const r = value as Record<string, unknown>;
  if (typeof r.label !== "string" || r.label === "") return undefined;
  return { label: r.label, pressed: r.pressed === true, icon: typeof r.icon === "string" && r.icon !== "" ? r.icon : "star" };
}

const optionalText = (value: unknown): string | undefined => (typeof value === "string" && value !== "" ? value : undefined);

/** The options of a `ui-radio-group` or `ui-listbox`; an entry without a string `value` is left out. */
export function choiceOptionsOf(value: unknown): DrawnChoice[] {
  if (!Array.isArray(value)) return [];
  const out: DrawnChoice[] = [];
  for (const o of value.slice(0, MAX_CHOICES)) {
    if (typeof o !== "object" || o === null || Array.isArray(o)) continue;
    const r = o as Record<string, unknown>;
    if (typeof r.value !== "string") continue;
    out.push({
      value: r.value,
      label: typeof r.label === "string" ? r.label : r.value,
      detail: optionalText(r.detail),
      badge: optionalText(r.badge),
      badgeTone: r.badgeTone === undefined ? undefined : toneOf(r.badgeTone),
      icon: optionalText(r.icon),
      disabled: r.disabled === true,
      trailing: optionalText(r.trailing),
      group: optionalText(r.group),
      toggle: choiceToggleOf(r.toggle),
    });
  }
  return out;
}

/** At most this many `groups` of a list box are read. */
export const MAX_LISTBOX_GROUPS = 50;

/** A list box's group heading as the shell draws it. */
export interface DrawnGroup {
  key: string;
  label: string;
  trailing: string | undefined;
}

/** A `ui-listbox`'s `groups`; an entry without a string `key` and `label` is left out, a repeated key keeps its first. */
export function listboxGroupsOf(value: unknown): DrawnGroup[] {
  if (!Array.isArray(value)) return [];
  const out: DrawnGroup[] = [];
  for (const g of value.slice(0, MAX_LISTBOX_GROUPS)) {
    if (typeof g !== "object" || g === null || Array.isArray(g)) continue;
    const r = g as Record<string, unknown>;
    if (typeof r.key !== "string" || typeof r.label !== "string" || out.some((o) => o.key === r.key)) continue;
    out.push({ key: r.key, label: r.label, trailing: optionalText(r.trailing) });
  }
  return out;
}

/** A field's `maxLength` (`ui-text-field`, `ui-tab`): a whole number from 1 to 10,000; anything else is none. */
export function maxLengthOf(value: unknown): number | undefined {
  return typeof value === "number" && Number.isInteger(value) && value >= 1 && value <= 10_000 ? value : undefined;
}

/**
 * A `ui-tab`'s `mark`: an object with a non-blank `label`, its `icon` and `text` kept when they are
 * non-empty text; none for anything else. The text stays text: the strip draws it as a text node.
 */
export function tabMarkOf(value: unknown): TabMark | undefined {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return undefined;
  const r = value as Record<string, unknown>;
  const label = typeof r.label === "string" ? r.label.trim() : "";
  if (label === "") return undefined;
  const text = typeof r.text === "string" ? r.text.trim() : "";
  return { label, icon: optionalText(r.icon), text: text === "" ? undefined : text };
}

/** The longest `keyHint` a text field draws. */
export const MAX_KEY_HINT = 12;

/** A text field's `keyHint`: a short text; none when empty or longer than {@link MAX_KEY_HINT}. */
export function keyHintOf(value: unknown): string | undefined {
  const text = optionalText(value);
  return text !== undefined && text.length <= MAX_KEY_HINT ? text : undefined;
}

/** A `ui-splitter`'s first region's share and its bounds, in percent: 50 within 10 and 90 by default. */
export function splitShareOf(record: Record<string, unknown>): { value: number; min: number; max: number } {
  const percent = (v: unknown, fallback: number) => (typeof v === "number" && Number.isFinite(v) ? Math.min(100, Math.max(0, v)) : fallback);
  let min = percent(record.min, 10);
  let max = percent(record.max, 90);
  if (min > max) [min, max] = [max, min];
  return { value: Math.min(max, Math.max(min, percent(record.value, 50))), min, max };
}

/** The longest path a view may give a file selector (`value`, `start`). */
export const MAX_PATH_PROP = 4096;
/** At most this many `extensions`, each at most this long. */
export const MAX_EXTENSIONS = 20;
export const MAX_EXTENSION_LENGTH = 16;

/** A file selector's `mode`; `any` for anything else. */
export function pathModeOf(value: unknown): "file" | "folder" | "any" {
  return value === "file" || value === "folder" ? value : "any";
}

/** A `value` or `start` path: as given when it is text within {@link MAX_PATH_PROP}, else none. */
export function pathPropOf(value: unknown): string {
  return typeof value === "string" && value.length <= MAX_PATH_PROP ? value : "";
}

/**
 * The `extensions` of a file selector: lowercase letters and digits without the dot, at most
 * {@link MAX_EXTENSIONS} of {@link MAX_EXTENSION_LENGTH}; a list breaking a limit gives none, so
 * a bad prop never narrows a pick to a wrong guess.
 */
export function extensionsOf(value: unknown): string[] {
  if (!Array.isArray(value) || value.length > MAX_EXTENSIONS) return [];
  const ok = (e: unknown): e is string => typeof e === "string" && e.length <= MAX_EXTENSION_LENGTH && /^[a-z0-9][a-z0-9_+-]*$/.test(e);
  return value.every(ok) ? value : [];
}

/** A whole number from a prop (a number or its text), within `min` and `max`; `fallback` for anything else. */
function wholeOf(value: unknown, min: number, max: number, fallback: number): number {
  const n = numeric(value);
  return Number.isInteger(n) ? Math.min(max, Math.max(min, n)) : fallback;
}

/** A `ui-grid`'s columns, 1 to {@link MAX_GRID_COLUMNS}; 1 for anything else. */
export function gridColumnsOf(value: unknown): number {
  return wholeOf(value, 1, MAX_GRID_COLUMNS, 1);
}

/** A `ui-grid`'s `maxRows`: the most rows a resize may give, 1 to {@link MAX_GRID_ROWS}; that when absent or bad. */
export function gridMaxRowsOf(value: unknown): number {
  return wholeOf(value, 1, MAX_GRID_ROWS, MAX_GRID_ROWS);
}

/**
 * Where a grid cell goes, as CSS grid lines: `auto` start when not placed, spans of at least 1.
 * `fit`: present (true) when its `rows` is `"fit"`: one row, as tall as its content.
 */
export interface GridPlace {
  column: number | "auto";
  row: number | "auto";
  columns: number;
  rows: number;
  fit?: true;
}

/**
 * A `ui-grid-cell`'s place in a grid of `columns`, kept inside it: a column past the last is the
 * last, a column span is cut at the grid's edge, a row and a row span are capped. A missing or
 * bad `column` or `row` lets the grid place it. `rows: "fit"` is one row, marked `fit`.
 */
export function gridPlaceOf(props: Record<string, unknown>, columns: number): GridPlace {
  const column = props.column === undefined ? "auto" : wholeOf(props.column, 1, columns, 0) || "auto";
  const row = props.row === undefined ? "auto" : wholeOf(props.row, 1, MAX_GRID_ROW, 0) || "auto";
  const room = columns - (column === "auto" ? 1 : column) + 1;
  const place: GridPlace = { column, row, columns: wholeOf(props.columns, 1, room, 1), rows: wholeOf(props.rows, 1, MAX_GRID_ROWS, 1) };
  if (props.rows === "fit") place.fit = true;
  return place;
}

/** A table column as the shell draws it. */
export interface DrawnColumn {
  label: string;
  align: "start" | "end";
  /** The heading is a button that sorts (set only when the view asked). */
  sortable?: true;
  /** Hidden while the table's box is narrower than this size class (set only when the view asked). */
  hideBelow?: "regular" | "wide";
}

/** A `ui-table`'s `columns`, at most {@link MAX_TABLE_COLUMNS}; an entry that is not an object is an empty heading. */
export function tableColumnsOf(value: unknown): DrawnColumn[] {
  if (!Array.isArray(value)) return [];
  return value.slice(0, MAX_TABLE_COLUMNS).map((c) => {
    const r = typeof c === "object" && c !== null && !Array.isArray(c) ? (c as Record<string, unknown>) : {};
    const column: DrawnColumn = { label: textOf(r.label), align: r.align === "end" ? "end" : "start" };
    if (r.sortable === true) column.sortable = true;
    if (r.hideBelow === "regular" || r.hideBelow === "wide") column.hideBelow = r.hideBelow;
    return column;
  });
}

/** A progress bar's state: its value and max, or `null` when it is not known. */
export function progressOf(value: unknown, max: unknown): { value: number; max: number } | null {
  const top = typeof max === "number" && Number.isFinite(max) && max > 0 ? max : 100;
  if (typeof value !== "number" || !Number.isFinite(value)) return null;
  return { value: Math.min(top, Math.max(0, value)), max: top };
}
