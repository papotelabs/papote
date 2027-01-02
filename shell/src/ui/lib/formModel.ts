// What the forms family reads from a view's props, and the arithmetic behind it: a slider's track,
// a typed number, tags, rows of names and values, the options a combobox narrows. Pure: the drawing
// is in RangeSlider.tsx, NumberField.tsx, Combobox.tsx, MultiPicker.tsx, TagInput.tsx, KvEditor.tsx
// and IconPicker.tsx; the bridge is ui/plugins/RemoteForms.tsx. A view is untrusted: every reader
// takes `unknown` and gives something safe to draw.

import { FORM_MAX_ITEMS, FORM_TEXT_MAX, type KvEntry } from "@papote/plugin";

const record = (v: unknown): Record<string, unknown> | null => (typeof v === "object" && v !== null && !Array.isArray(v) ? (v as Record<string, unknown>) : null);
const optional = (v: unknown): string | undefined => (typeof v === "string" && v !== "" ? v : undefined);
const cut = (text: string): string => (text.length > FORM_TEXT_MAX ? text.slice(0, FORM_TEXT_MAX) : text);

/** A finite number as it is; `fallback` for anything else (a numeric string is not one). */
export function finiteOf(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

/** A slider's track. */
export interface Track {
  min: number;
  max: number;
  step: number;
}

/** `min` 0, `max` 100, `step` 1 when absent or bad; a `max` under `min` is `min`; a step that is not above 0 is 1. */
export function trackOf(fields: Record<string, unknown>): Track {
  const min = finiteOf(fields.min, 0);
  const max = Math.max(min, finiteOf(fields.max, 100));
  const step = finiteOf(fields.step, 1);
  return { min, max, step: step > 0 ? step : 1 };
}

/** `value` snapped to the track's steps and kept within it; `min` when it is not a number. */
export function snapTo(value: unknown, t: Track): number {
  const v = finiteOf(value, t.min);
  const steps = Math.round((Math.min(t.max, Math.max(t.min, v)) - t.min) / t.step);
  // Rounding in steps can land a hair past `max` or off by a float tail (0.1 + 0.2): trim both.
  const snapped = t.min + steps * t.step;
  return Math.min(t.max, Number(snapped.toPrecision(12)));
}

/** A range's two ends on the track, `low` never past `high`. */
export function rangeOf(low: unknown, high: unknown, t: Track): { low: number; high: number } {
  const a = snapTo(low, t);
  const b = snapTo(high ?? t.max, t);
  return a <= b ? { low: a, high: b } : { low: b, high: a };
}

/** The range after the person moved one thumb to `to`: that thumb stops at the other. */
export function moveThumb(range: { low: number; high: number }, thumb: "low" | "high", to: number, t: Track): { low: number; high: number } {
  const v = snapTo(to, t);
  return thumb === "low" ? { low: Math.min(v, range.high), high: range.high } : { low: range.low, high: Math.max(v, range.low) };
}

/** A fraction from 0 to 1 of `value` along the track (0 for a track of no length). */
export function shareOf(value: number, t: Track): number {
  return t.max === t.min ? 0 : Math.min(1, Math.max(0, (value - t.min) / (t.max - t.min)));
}

/** A number field's bounds: only the finite ones given; `step` only above 0. */
export function boundsOf(fields: Record<string, unknown>): { min?: number; max?: number; step?: number } {
  const out: { min?: number; max?: number; step?: number } = {};
  if (typeof fields.min === "number" && Number.isFinite(fields.min)) out.min = fields.min;
  if (typeof fields.max === "number" && Number.isFinite(fields.max)) out.max = fields.max;
  if (typeof fields.step === "number" && Number.isFinite(fields.step) && fields.step > 0) out.step = fields.step;
  return out;
}

/** What a number field shows for its `value`: the number's text, or empty for `null`, absent or anything else. */
export function numberText(value: unknown): string {
  return typeof value === "number" && Number.isFinite(value) ? String(value) : "";
}

const DECIMALS = new Map<string, string>();

/** The mark `locale` writes before a number's decimals (`.` in English, `,` in French). */
function decimalMark(locale: string | undefined): string {
  const key = locale ?? "";
  let mark = DECIMALS.get(key);
  if (mark === undefined) {
    mark = new Intl.NumberFormat(locale).formatToParts(1.5).find((p) => p.type === "decimal")?.value ?? ".";
    DECIMALS.set(key, mark);
  }
  return mark;
}

/** Thousands grouped with commas, as English writes them: `1,000`, `-12,345.5`. */
const COMMA_GROUPED = /^[-+]?\d{1,3}(?:,\d{3})+(?:\.\d+)?$/;

/**
 * A typed text as a number kept within the bounds; `null` when it is empty or not a number. A
 * comma is the decimal mark (`1,5`), but where `locale` writes `.` for it, commas between
 * groups of three figures are thousands (`1,000`). Two marks otherwise (`1,2.3`) are no number.
 */
export function parseNumber(text: string, bounds: { min?: number; max?: number }, locale?: string): number | null {
  const typed = text.trim();
  if (typed === "") return null;
  let t: string;
  if (decimalMark(locale) === "." && COMMA_GROUPED.test(typed)) t = typed.replaceAll(",", "");
  else if ((typed.match(/[.,]/g)?.length ?? 0) > 1) return null;
  else t = typed.replace(",", ".");
  const n = Number(t);
  if (!Number.isFinite(n)) return null;
  const hi = bounds.max === undefined ? n : Math.min(bounds.max, n);
  return bounds.min === undefined ? hi : Math.max(bounds.min, hi);
}

/** A `value` list as texts: the strings only, at most {@link FORM_MAX_ITEMS}, each cut. */
export function textListOf(value: unknown, max: number = FORM_MAX_ITEMS): string[] {
  if (!Array.isArray(value)) return [];
  const out: string[] = [];
  for (const v of value) {
    if (typeof v !== "string") continue;
    out.push(cut(v));
    if (out.length >= Math.min(max, FORM_MAX_ITEMS)) break;
  }
  return out;
}

/** A tag field's `maxTags`: a whole number from 1 to {@link FORM_MAX_ITEMS}; that many when absent or bad. */
export function maxTagsOf(value: unknown): number {
  return typeof value === "number" && Number.isInteger(value) && value >= 1 ? Math.min(value, FORM_MAX_ITEMS) : FORM_MAX_ITEMS;
}

/** `text` cut to at most `max` characters, counted as the server does (code points, not UTF-16 units). */
export function cutCodePoints(text: string, max: number): string {
  // Most text is short and has no surrogate: its length in units is then its length in characters.
  if (text.length <= max) return text;
  return Array.from(text).slice(0, max).join("");
}

/**
 * `tags` with what was typed added: the text is split at commas and new lines, each part trimmed,
 * cut to `maxLength` (when given); an empty part, a tag already there and what is past `max` are left out.
 */
export function addTags(tags: readonly string[], typed: string, max: number, maxLength?: number): string[] {
  const out = [...tags];
  for (const part of typed.split(/[,\n]/)) {
    let tag = part.trim();
    if (maxLength !== undefined && maxLength > 0) tag = cutCodePoints(tag, maxLength);
    if (tag === "" || out.includes(tag) || out.length >= max) continue;
    out.push(tag);
  }
  return out;
}

/** A kv editor's `entries`: objects with text `name` and `value`, at most {@link FORM_MAX_ITEMS}; anything else is left out. */
export function kvEntriesOf(value: unknown): KvEntry[] {
  if (!Array.isArray(value)) return [];
  const out: KvEntry[] = [];
  for (const raw of value) {
    const r = record(raw);
    if (!r) continue;
    out.push({ name: typeof r.name === "string" ? cut(r.name) : "", value: typeof r.value === "string" ? cut(r.value) : "" });
    if (out.length >= FORM_MAX_ITEMS) break;
  }
  return out;
}

/** A combobox's option as the shell draws it. */
export interface ComboChoice {
  value: string;
  label: string;
  detail: string | undefined;
  icon: string | undefined;
}

/** A combobox's `options`: entries with a text `value` (the label is the value when none is given), at most 500. */
export function comboOptionsOf(value: unknown): ComboChoice[] {
  if (!Array.isArray(value)) return [];
  const out: ComboChoice[] = [];
  for (const raw of value.slice(0, 500)) {
    const r = record(raw);
    if (!r || typeof r.value !== "string") continue;
    out.push({ value: r.value, label: typeof r.label === "string" && r.label !== "" ? r.label : r.value, detail: optional(r.detail), icon: optional(r.icon) });
  }
  return out;
}

/** The options whose label or value holds `query`, ignoring case; all of them for a blank query. */
export function matchOptions<T extends { value: string; label: string }>(options: readonly T[], query: string): T[] {
  const q = query.trim().toLowerCase();
  if (q === "") return [...options];
  return options.filter((o) => o.label.toLowerCase().includes(q) || o.value.toLowerCase().includes(q));
}

/** The chosen values after `value` is toggled, in the options' order; values no option has are dropped. */
export function toggled(options: readonly { value: string }[], chosen: readonly string[], value: string): string[] {
  const next = new Set(chosen);
  if (next.has(value)) next.delete(value);
  else next.add(value);
  return options.map((o) => o.value).filter((v) => next.has(v));
}

/** The text on a multi-picker's chip: the labels when few, else a count (`summary` with `{count}`), else the placeholder. */
export function chipText(labels: readonly string[], summary: string | undefined, placeholder: string, countText: (count: number) => string): string {
  if (labels.length === 0) return placeholder;
  if (summary?.includes("{count}") === true) return summary.replace("{count}", String(labels.length));
  const joined = labels.join(", ");
  return labels.length <= 2 && joined.length <= 40 ? joined : countText(labels.length);
}

/**
 * An icon picker's `icons`: Lucide-style names (lowercase letters, digits, dashes), at most 200;
 * undefined when absent, for the whole catalogue, which the picker takes from the library's chunk
 * (the SDK's ICON_CATALOGUE holds the same names, kept out of the shell's first bundle).
 */
export function iconListOf(value: unknown): string[] | undefined {
  if (!Array.isArray(value)) return undefined;
  const out: string[] = [];
  for (const v of value) {
    if (typeof v === "string" && /^[a-z0-9]+(-[a-z0-9]+)*$/.test(v) && v.length <= 40 && !out.includes(v)) out.push(v);
    if (out.length >= FORM_MAX_ITEMS) break;
  }
  return out;
}

/** The icons to draw: `icons`, with the chosen one first when it is not among them (it stays choosable). */
export function iconsWithChosen(icons: readonly string[], chosen: string): string[] {
  return chosen === "" || icons.includes(chosen) ? [...icons] : [chosen, ...icons];
}

/** An icon picker's `labels`: name to text, own entries only. */
export function iconLabelsOf(value: unknown): Record<string, string> {
  const r = record(value);
  const out: Record<string, string> = Object.create(null) as Record<string, string>;
  if (!r) return out;
  for (const [k, v] of Object.entries(r).slice(0, FORM_MAX_ITEMS)) if (typeof v === "string") out[k] = cut(v);
  return out;
}

/** The accessible name of an icon: its label, else its name with the dashes as spaces. */
export function iconName(name: string, labels: Readonly<Record<string, string>>): string {
  return Object.hasOwn(labels, name) ? (labels[name] ?? name) : name.replaceAll("-", " ");
}

/** A field's `hint` and `error`: non-empty text, cut; none for anything else. */
export function notesOf(fields: Record<string, unknown>): { hint?: string; error?: string } {
  const out: { hint?: string; error?: string } = {};
  const hint = optional(fields.hint);
  const error = optional(fields.error);
  if (hint !== undefined) out.hint = cut(hint);
  if (error !== undefined) out.error = cut(error);
  return out;
}

/** A button's name from a template: `{key}` filled in with `text`. */
export function named(template: string | undefined, key: string, text: string, fallback: string): string {
  return (template ?? fallback).replaceAll(`{${key}}`, text);
}
