// The look of the permission pages (wiki: Permissions and approval levels › 8): the size chips,
// the approval level editor, its locked rows and Always deny list, the Risk sizes table and the
// Granted and Blocked lists, as Tailwind class lists (src/styles/tailwind.css).

import { cx } from "../lib/native";

const CHIP = "inline-block flex-none rounded-pill border px-[0.45rem] text-xs font-semibold leading-[1.5] whitespace-nowrap";
/** A size, small, medium or large: quiet, pending, bad. */
export const SIZE_CHIP = {
  small: cx(CHIP, "border-border bg-surface-2 text-muted"),
  medium: cx(CHIP, "border-pending-border bg-pending-bg text-pending-text"),
  large: cx(CHIP, "border-bad-border bg-bad-bg text-bad-text"),
} as const;

/** A mark beside a row: Added here, Overridden, Locked, Changed. */
export const TAG = "inline-block rounded-sm bg-accent-soft px-[0.4rem] text-xs font-semibold text-accent-text";
export const TAG_QUIET = "inline-block rounded-sm bg-surface-2 px-[0.4rem] text-xs font-semibold text-muted";

/** The editor: the levels on the left, the chosen one on the right; one column on a narrow page. */
export const LV_LAYOUT = cx(
  "grid grid-cols-[13rem_minmax(0,1fr)] items-start gap-4",
  "@max-[56rem]/page:grid-cols-[minmax(0,1fr)]",
);
/** The levels' list. */
export const LV_NAV = "m-0 flex list-none flex-col gap-[2px] p-0";
export const LV_NAV_ITEM = cx(
  "flex w-full items-center gap-2 rounded-sm border-0 bg-transparent px-[0.6rem] py-[0.4rem] text-start text-sm text-inherit",
  "hover:bg-surface-2 aria-[current]:bg-accent-soft aria-[current]:font-semibold aria-[current]:text-accent-text",
);
/** The chosen level: its head, then its rules. */
export const LV_MAIN = "flex min-inline-0 flex-col gap-3";
export const LV_HEAD = "flex flex-wrap items-center gap-2";
export const LV_NAME = "m-0 flex-[1_1_12rem] text-md font-semibold";

/** The rules: one row each, as a list. */
export const LV_RULES = "m-0 flex list-none flex-col p-0";
const LV_ROW = "grid grid-cols-[minmax(0,1fr)_auto_auto_auto] items-center gap-x-3 gap-y-1 border-bs border-border py-2 text-sm first:border-bs-0";
/** A rule: its words and item, its size condition, its state, its buttons; on a narrow page the three controls keep one line under the words. */
export const LV_RULE = cx(
  LV_ROW,
  "@max-[56rem]/page:grid-cols-[auto_minmax(0,1fr)_auto] @max-[56rem]/page:items-start @max-[56rem]/page:[&>:first-child]:col-span-full",
  "@max-[30rem]/page:grid-cols-[minmax(0,1fr)_auto]",
);
/** A row that cannot be moved or removed: the locked ones and Everything else. */
export const LV_RULE_FIXED = cx(LV_ROW, "@max-[56rem]/page:grid-cols-[minmax(0,1fr)_auto] bg-surface-2 -mx-2 px-2 rounded-sm");
/** An Always deny row: its words and item, then Deny and its bin at the row's end, on one line at any width. */
export const LV_DENY_ROW = "grid grid-cols-[minmax(0,1fr)_auto_auto] items-center gap-x-3 gap-y-1 border-bs border-border py-2 text-sm first:border-bs-0";
/** A rule's state, and "once a turn" beside it on an Ask; under it only when the row has no room. */
export const LV_STATE = "flex flex-wrap items-center gap-x-3 gap-y-1";
export const LV_ITEM = "flex min-inline-0 flex-col gap-[0.15rem]";
/** What the row is about, in plain words: its headline; the item as written comes after, small and monospaced. */
export const LV_ITEM_NAME = "font-semibold [overflow-wrap:anywhere]";
export const LV_ITEM_CODE = "font-mono text-xs text-muted [overflow-wrap:anywhere]";
export const LV_WORDS = "text-xs text-muted";
/** "Never used: …" under a rule. */
export const LV_NEVER = "m-0 text-xs text-pending-text";
/** The row the Try it answer points at. */
export const LV_HIT = "shadow-[inset_3px_0_0_var(--accent)] bg-accent-soft";
/** A rule's drag handle: two columns of dots, the grab cursor; the row's buttons do the same from a keyboard. */
export const LV_HANDLE = "cursor-grab select-none text-xs leading-none tracking-[-0.15em] text-muted hover:text-text";
export const LV_BUTTONS = "inline-flex items-center gap-[2px]";

/** A form's row; its buttons are as tall as the fields beside them (the same padding and text size). */
const LV_FORM_ROW = cx(
  "flex flex-wrap items-end gap-2 border-bs border-border pbs-3 [&_.ui-text-field[aria-invalid=true]]:border-bad-text",
  "[&_.ui-button]:py-[0.4rem] [&_.ui-button]:text-sm",
);
/** Add rule, Always deny's and Risk sizes' add-a-row forms: the kind, then the tail (LV_FORM_TAIL). */
export const LV_FORM = LV_FORM_ROW;
/**
 * The value field and what follows it, kept together: beside the kind while there is room, else on
 * its own line; the field takes the room left, and the end (LV_FORM_END) wraps under it only when
 * the field would be narrower than 8rem. `wide`, with a third control: the tail takes a line of its own.
 */
const TAIL = "flex min-inline-0 flex-wrap items-end gap-2 [&>.ui-text-field]:min-inline-0 [&>.ui-text-field]:flex-[1_1_8rem]";
export const LV_FORM_TAIL = cx(TAIL, "flex-[1_1_12rem]");
export const LV_FORM_TAIL_WIDE = cx(TAIL, "flex-[1_1_22rem]");
/** The third control, if any, and Add: never apart. */
export const LV_FORM_END = "flex flex-none items-end gap-2";
/** Try it: a one-line field under its label, which takes the room left (never the field, whose label is a column), and its button beside it. */
export const LV_TRY = cx(LV_FORM_ROW, "[&>.ui-field]:flex-[1_1_14rem]");
export const LV_ANSWER = "m-0 text-sm [&_b]:font-semibold";

/** The Risk sizes table: a heading per kind, then a row per item with its three buttons. */
export const RS_GROUP = "flex flex-col border-bs border-border pbs-2 first:border-bs-0";
export const RS_GROUP_HEAD = "m-0 text-sm font-semibold";
export const RS_ROW = cx(
  "grid grid-cols-[minmax(0,1fr)_auto_auto] items-center gap-x-3 gap-y-1 py-[0.3rem] text-sm",
  "@max-[35rem]/page:grid-cols-[minmax(0,1fr)_auto]",
);

/** Granted and Blocked lists. */
export const PL_LIST = "m-0 flex list-none flex-col p-0";
export const PL_ROW = cx(
  "grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-3 gap-y-1 border-bs border-border py-2 text-sm first:border-bs-0",
  "@max-[35rem]/page:grid-cols-[minmax(0,1fr)]",
);
export const PL_MAIN = "flex min-inline-0 flex-col gap-[0.2rem]";
export const PL_HEAD = "flex flex-wrap items-baseline gap-x-2 gap-y-[0.2rem]";
export const PL_META = "text-xs text-muted [overflow-wrap:anywhere]";
export const PL_BUTTONS = "inline-flex flex-wrap items-center gap-2";
