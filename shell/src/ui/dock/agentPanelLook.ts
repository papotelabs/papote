// The agent chip panel's looks (AgentPanel.tsx and its parts; mockup: pame/Proposal 6): the wide
// panel's three columns over a foot that stays in view, and the narrow one's steps. Each list
// scrolls in its own column; the panel itself never scrolls. Every class list is written whole for
// Tailwind; colours are the theme's tokens, so both themes follow.

import { TEXT_LINK } from "../lib/linkLook";
import { cx } from "../lib/native";

/**
 * The Popover around it: a column with no padding of its own, never scrolled (its lists are); the
 * touch Close row, when shown, without the margins that take back a padded popover's.
 */
export const PANEL_POP = "flex flex-col p-0! overflow-hidden! [&>.ui-popover-close]:m-0!";
/** Its body: 480 px tall (400 px narrow), less when the window leaves less room under or above the chip. */
export const BODY_WIDE = "flex min-block-0 flex-[0_1_auto] flex-col block-[30rem]";
export const BODY_NARROW = "flex min-block-0 flex-[0_1_auto] flex-col block-[25rem]";

/** The three columns, Agent | Provider | Model, ruled apart. */
export const COLUMNS = "grid min-block-0 flex-1 grid-cols-[minmax(0,1fr)_1px_11.875rem_1px_minmax(0,1fr)] pbs-2";
export const VLINE = "bg-border";
export const COL = "flex min-block-0 min-inline-0 flex-col";
/** A column's head: its name, and the agents' search beside it. */
export const COL_HEAD = "flex block-[2.25rem] flex-none items-center gap-[0.625rem] pe-2 ps-4 text-xs font-bold text-muted";
export const COL_SEARCH = "min-inline-0 flex-1";
/** A column's list: it alone scrolls; the gutter is kept, so a scrolled list's rows are as wide as the others'. */
export const LIST = "flex min-block-0 flex-1 flex-col overflow-y-auto overscroll-contain px-[0.375rem] pbe-2 [scrollbar-gutter:stable]";
/** A list's own heading drawn above it ("8 models"), its note at the end. */
export const GROUP = "flex min-block-[1.5rem] flex-none items-center gap-2 px-2 text-xs font-semibold text-muted";
export const GROUP_NOTE = "ms-auto truncate font-normal";
/** A short muted line in a column (none matches, the provider gone). */
export const LINE = "m-0 px-2 py-1 text-xs text-muted";
/** "5 not set up · Set up ›" at the Provider column's end. */
export const OFF = "mbs-auto flex min-block-[2rem] flex-none items-center gap-2 px-[0.625rem] text-xs text-muted whitespace-nowrap";
export const OFF_TEXT = "min-inline-0 truncate cursor-help underline decoration-dotted underline-offset-2";
export const OFF_LINK = cx("ms-auto text-xs", TEXT_LINK);
/** The plan's usage under the Model column's list. */
export const PLAN = "flex-none border-bs border-border pbs-1";

/** The foot: Effort, then Approval beside the notes; always in view. */
export const FOOT = "flex flex-none flex-col gap-2 border-bs border-border-strong py-3";
export const FOOT_ROW = "flex min-inline-0 items-center gap-2 px-4";
export const FOOT_KEY = "inline-[3.5rem] flex-none text-xs font-bold text-muted";
export const FOOT_KEY_OFF = "inline-[3.5rem] flex-none text-xs font-bold text-muted opacity-50";
/** The Effort buttons share the row's width, one line, Auto the widest. */
export const EFFORT = "inline-full! min-inline-0 flex-1 flex-nowrap [&>button]:flex-1 [&>button]:justify-center [&>button]:px-1! [&>button]:whitespace-nowrap [&>button:first-child]:flex-[1.6]";
export const EFFORT_OFF = cx(EFFORT, "opacity-50");
export const APPROVAL = "min-inline-0 flex-1";
/** Approval and the notes side by side (wide), or one under the other (narrow). */
export const HALVES = "grid grid-cols-2 items-center gap-x-2 gap-y-1";
export const STACK = "flex flex-col gap-1";
export const NOTES = "flex min-inline-0 flex-col gap-1 px-4";
export const NOTE = "m-0 text-xs text-muted";
export const DEFAULTS = "text-xs text-muted underline underline-offset-2 hover:text-text";
export const ERROR = "mx-4 flex flex-col gap-1";

/* ---------- Narrow: one step at a time ---------- */

/** A step's head: the back arrow, the step's name, the provider on the Model step. */
export const STEP_HEAD = "flex block-[2.75rem] flex-none items-center gap-2 border-be border-border pe-3 ps-2";
export const STEP_TITLE = "m-0 text-sm font-bold";
export const STEP_PROVIDER = "ms-auto flex min-inline-0 items-center gap-[0.375rem] truncate text-xs text-muted";
export const STEP_SEARCH = "flex-none px-3 pbs-2 pbe-1";
export const STEP_LIST = "flex min-block-0 flex-1 flex-col overflow-y-auto overscroll-contain px-[0.375rem] pbs-[0.375rem] pbe-2 [scrollbar-gutter:stable]";
/** The summary: three rows that each open a step; its spare room sits above the foot. */
export const SUMMARY = "flex flex-none flex-col px-[0.375rem] pbs-2";
export const SPACER = "flex-1";
