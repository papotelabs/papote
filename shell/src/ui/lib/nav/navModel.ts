// What the navigation family reads from a view's props (breadcrumb, toolbar, split button), and the
// arithmetic of what fits in a row. Pure: the drawing is in Breadcrumb.tsx, Toolbar.tsx,
// SplitButton.tsx and Picker.tsx; the bridge is ui/plugins/RemoteNav.tsx.

import { NAV_MAX_ITEMS, type BreadcrumbItem, type SplitOption, type ToolbarItem } from "@papote/plugin";
import { textOf, toneOf } from "../../../plugins/components";

const record = (v: unknown): Record<string, unknown> | null => (typeof v === "object" && v !== null && !Array.isArray(v) ? (v as Record<string, unknown>) : null);
const optional = (v: unknown): string | undefined => (typeof v === "string" && v !== "" ? v : undefined);

/** A breadcrumb's `items`: entries with a text `key`; the label is the key when none is given. */
export function breadcrumbItemsOf(value: unknown): BreadcrumbItem[] {
  if (!Array.isArray(value)) return [];
  const out: BreadcrumbItem[] = [];
  for (const raw of value.slice(0, NAV_MAX_ITEMS)) {
    const r = record(raw);
    if (!r || typeof r.key !== "string") continue;
    out.push({ key: r.key, label: typeof r.label === "string" ? r.label : r.key, icon: optional(r.icon) });
  }
  return out;
}

/** How a toolbar entry stands: `always` for anything but `auto` and `menu`. */
export function showOf(value: unknown): "always" | "auto" | "menu" {
  return value === "auto" || value === "menu" ? value : "always";
}

/** A toolbar's `items`: entries with a text `key`; a repeated key keeps its first. */
export function toolbarItemsOf(value: unknown): ToolbarItem[] {
  if (!Array.isArray(value)) return [];
  const out: ToolbarItem[] = [];
  for (const raw of value.slice(0, NAV_MAX_ITEMS)) {
    const r = record(raw);
    if (!r || typeof r.key !== "string" || out.some((o) => o.key === r.key)) continue;
    out.push({
      key: r.key,
      label: typeof r.label === "string" ? r.label : r.key,
      icon: optional(r.icon),
      tone: r.tone === undefined ? undefined : toneOf(r.tone),
      disabled: r.disabled === true,
      pressed: typeof r.pressed === "boolean" ? r.pressed : undefined,
      danger: r.danger === true,
      iconOnly: r.iconOnly === true,
      separator: r.separator === true,
      show: showOf(r.show),
    });
  }
  return out;
}

/** A split button's `options`: entries with a text `key`. */
export function splitOptionsOf(value: unknown): SplitOption[] {
  if (!Array.isArray(value)) return [];
  const out: SplitOption[] = [];
  for (const raw of value.slice(0, NAV_MAX_ITEMS)) {
    const r = record(raw);
    if (!r || typeof r.key !== "string") continue;
    out.push({
      key: r.key,
      label: typeof r.label === "string" ? r.label : r.key,
      icon: optional(r.icon),
      detail: optional(r.detail),
      danger: r.danger === true,
      disabled: r.disabled === true,
    });
  }
  return out;
}

/** A picker's `width` in rem: a finite number from 10 to 40; anything else is none. */
export function pickerWidthOf(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) && value >= 10 && value <= 40 ? value : undefined;
}

/** More options than this get a filter field when the view does not say. */
export const PICKER_FILTER_FROM = 8;

/** Whether a picker draws its filter: the view's `filter` when it gave one, else when there are many options. */
export function pickerFilters(filter: unknown, optionCount: number): boolean {
  return typeof filter === "boolean" ? filter : optionCount > PICKER_FILTER_FROM;
}

/** The options whose label, detail or value holds every word of `query`, ignoring case; all of them when it is blank. */
export function filterOptions<T extends { value: string; label: string; detail?: string }>(options: readonly T[], query: string): T[] {
  const words = query.toLowerCase().split(/\s+/).filter((w) => w !== "");
  if (words.length === 0) return [...options];
  return options.filter((o) => {
    const hay = `${o.label} ${o.detail ?? ""} ${o.value}`.toLowerCase();
    return words.every((w) => hay.includes(w));
  });
}

/** What a toolbar entry's label is shown as: it is drawn in the bar unless `iconOnly` (and an icon exists). */
export function labelShown(item: ToolbarItem): boolean {
  return !(item.iconOnly === true && item.icon !== undefined);
}

/** An entry as the fit sees it: where it may stand and how wide it is drawn, in px. */
export interface Fittable {
  show: "always" | "auto" | "menu";
  width: number;
}

/**
 * Which entries stand in the bar, given the room. `menu` entries never do. Everything that is not
 * `menu` stays when it all fits and no entry is `menu`; otherwise the overflow button takes
 * `moreWidth` and `auto` entries leave from the last until the rest fits (`always` entries stay,
 * whatever the room). `gap` is the space between two entries.
 */
export function toolbarFit(items: readonly Fittable[], available: number, moreWidth: number, gap: number): boolean[] {
  const inBar = items.map((i) => i.show !== "menu");
  const used = (): number => {
    const widths = items.filter((_, k) => inBar[k]).map((i) => i.width);
    return widths.reduce((a, b) => a + b, 0) + gap * Math.max(0, widths.length - 1);
  };
  const hasMenu = (): boolean => inBar.some((b) => !b);
  if (!hasMenu() && used() <= available) return inBar;
  for (let k = items.length - 1; k >= 0; k--) {
    if (used() + gap + moreWidth <= available) break;
    if (inBar[k] && items[k]?.show === "auto") inBar[k] = false;
  }
  return inBar;
}

/** A toolbar's widths in px: `full` with every entry it may show drawn, `least` once all it can fold is folded. */
export interface ToolbarSize {
  full: number;
  least: number;
}

/**
 * The room a toolbar wants (`full`: every entry but the `menu` ones, and the overflow button when
 * there are any) and the least it can do with (`always` entries, and the overflow button when any
 * entry may go to the menu), each rounded up and one px more, so a bar given exactly `full` keeps
 * everything (layout rounds widths). No entry: both 0.
 */
export function toolbarSize(items: readonly Fittable[], moreWidth: number, gap: number): ToolbarSize {
  if (items.length === 0) return { full: 0, least: 0 };
  const row = (widths: number[]) => Math.ceil(widths.reduce((a, b) => a + b, 0) + gap * Math.max(0, widths.length - 1)) + 1;
  const shown = items.filter((i) => i.show !== "menu").map((i) => i.width);
  const kept = items.filter((i) => i.show === "always").map((i) => i.width);
  return {
    full: row(items.some((i) => i.show === "menu") ? [...shown, moreWidth] : shown),
    least: row(items.some((i) => i.show !== "always") ? [...kept, moreWidth] : kept),
  };
}

/**
 * How many steps of a breadcrumb to draw, counted from the last: the last always, then the ones
 * before it while they fit beside the `…` button (`moreWidth`) that stands for the folded ones.
 * `widths` are the steps' own widths, separator included; the result is `widths.length` when all fit.
 */
export function breadcrumbFit(widths: readonly number[], available: number, moreWidth: number): number {
  const total = widths.reduce((a, b) => a + b, 0);
  if (total <= available || widths.length <= 1) return widths.length;
  let kept = 1;
  let used = (widths.at(-1) ?? 0) + moreWidth;
  for (let k = widths.length - 2; k >= 1; k--) {
    const w = widths[k] ?? 0;
    if (used + w > available) break;
    used += w;
    kept += 1;
  }
  return kept;
}

/** A text prop trimmed to an accessible name: the fallback when blank. */
export function nameOf(value: unknown, fallback: string): string {
  return textOf(value).trim() || fallback;
}
