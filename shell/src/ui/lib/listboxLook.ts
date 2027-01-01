// `ui-listbox`'s looks and its runs of options under their group headings (lib/Listbox.tsx draws
// them). Pure: the tests read it.

import { FOCUS_INSET, TOUCH } from "./look";
import { cx } from "./native";

/** A row: the chosen one tinted, its label in the accent; a disabled one faded. */
export const ITEM = cx(
  "ui-listbox-item group flex cursor-pointer items-center gap-2 inline-full rounded-sm border border-transparent px-2 py-[0.35rem] text-start text-sm",
  "not-aria-selected:hover:bg-surface-2 aria-selected:border-accent-line aria-selected:bg-accent-soft aria-disabled:cursor-default aria-disabled:opacity-60",
  "[&_.ui-icon]:inline-[0.95rem] [&_.ui-icon]:block-[0.95rem]",
  FOCUS_INSET,
  TOUCH,
);
export const ITEM_LABEL = "flex-1 min-inline-0 truncate group-aria-selected:font-semibold group-aria-selected:text-accent-text";
/** With `detailBelow`: the label and its detail in a column, both wrapping, the row's other parts at its top. */
export const ITEM_TOP = "items-start [&>.ui-icon]:mbs-[0.15rem]";
export const ITEM_TEXT = "flex flex-1 flex-col min-inline-0 [overflow-wrap:anywhere] leading-[1.3]";
export const ITEM_TEXT_LABEL = "ui-listbox-label group-aria-selected:font-semibold group-aria-selected:text-accent-text";
/** `mono`: the label in the code font, at the small size the code font reads at, semibold (the mockup's branch rows). */
export const ITEM_LABEL_MONO = "font-mono text-xs font-semibold";
export const ITEM_DETAIL_BELOW = "ui-listbox-detail text-xs text-muted";
/** `trailing`: plain muted text at the row's end, its figures lined up (`↑3 ↓1`). */
export const ITEM_TRAILING = "ui-listbox-trailing flex-none text-xs whitespace-nowrap text-muted tabular-nums";
/**
 * An option's toggle (a star) at the row's end: hidden until the row is hovered or holds the
 * focus, always shown while pressed (`data-pressed`), filled in the accent then; always shown where
 * nothing hovers (touch). No focus of its own (Listbox.tsx: Shift+Enter on the row), a hit area of
 * the row's height.
 */
export const ITEM_TOGGLE = cx(
  "ui-listbox-toggle flex flex-none cursor-pointer items-center justify-center self-stretch rounded-sm border-0 bg-transparent px-1 text-muted",
  "opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 pointer-coarse:opacity-100",
  "hover:text-accent-text data-pressed:opacity-100 data-pressed:text-accent-text data-pressed:[&_svg]:fill-current",
  "[&_.ui-icon]:inline-[0.9rem] [&_.ui-icon]:block-[0.9rem]",
  "focus-visible:outline-2 focus-visible:outline-accent focus-visible:outline-offset-[-2px]",
);
/** The check at the end of the row (`check: "end"`). */
export const CHECK_END = "ui-listbox-check inline-[0.9rem] flex-none text-center font-bold text-accent-text";
/** `check: "start"`: a leading column holding the chosen item's check, or the item's icon, muted. */
export const LEAD_COLUMN = "ui-listbox-lead flex inline-[1rem] flex-none items-center justify-center text-xs font-bold text-accent-text [&_.ui-icon]:text-muted";
/** A group heading: small capitals, muted, its trailing text at the end in plain case (the mockup's `.pop-label`). */
export const GROUP_HEADING = "ui-listbox-heading flex items-center gap-2 px-2 pbs-2 pbe-1 text-xs font-bold text-muted";
export const GROUP_TRAILING = "ui-listbox-heading-trailing ms-auto font-medium tracking-normal normal-case";

/** A heading as the list box reads it. */
export interface ListboxHeading {
  key: string;
  label: string;
  trailing?: string;
}

/** A run of options, `start` to `end` (excluded) in the list, under `heading` when one names its group. */
export interface ListboxRun {
  heading: ListboxHeading | undefined;
  start: number;
  end: number;
}

/**
 * The options in runs of one `group` each, in their order: a run starts where an option's group
 * differs from the one before it. A run gets the heading whose `key` is its group; a group named
 * by no heading, or no group, gets none. No headings: one run of everything.
 */
export function listboxRuns(groups: readonly (string | undefined)[], headings: readonly ListboxHeading[]): ListboxRun[] {
  if (groups.length === 0) return [];
  if (headings.length === 0) return [{ heading: undefined, start: 0, end: groups.length }];
  const runs: ListboxRun[] = [];
  groups.forEach((group, i) => {
    const last = runs.at(-1);
    if (last !== undefined && groups[last.start] === group) {
      last.end = i + 1;
      return;
    }
    runs.push({ heading: group === undefined ? undefined : headings.find((h) => h.key === group), start: i, end: i + 1 });
  });
  return runs;
}
