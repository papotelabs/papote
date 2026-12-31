// The robot in the top bar and its popover's rows (Agents.tsx, AgentsMenu.tsx, AgentsList.tsx), as
// Tailwind class lists, each written whole for Tailwind to find it here (wiki: UI component
// guidelines, rule 5). The button, its count and the popover's frame are the bell's (bellLook.ts).

import { cx } from "../lib/native";
import { TOUCH } from "./topbarLook";

/** The dot on the robot while a conversation needs the person: at its top end, in the need tone, still. */
export const AGENTS_NEED =
  "pointer-events-none absolute z-1 inset-bs-[-1px] end-[-3px] inline-[0.6rem] block-[0.6rem] rounded-[50%] border-2 border-surface bg-need max-regular:inset-bs-[7px] max-regular:end-[5px]";

/**
 * The dot on the robot while a conversation works and none needs the person: at its bottom end.
 * It pulses only where motion is welcome.
 */
export const AGENTS_DOT = cx(
  "pointer-events-none absolute z-1 inset-be-[-1px] end-[-3px] inline-[0.6rem] block-[0.6rem] rounded-[50%] border-2 border-surface bg-pending-text",
  "motion-safe:animate-pulse max-regular:inset-be-[7px] max-regular:end-[5px]",
);

/** The scope toggle's row, under the head. */
export const SCOPE = "m-0 flex min-inline-0 flex-none flex-wrap items-center gap-[0.4rem] border-0 border-be border-border px-4 py-3 max-regular:px-3";

/** A note under the toggle: the list may be out of date. */
export const NOTE = "flex-none border-be border-border bg-bg px-4 py-2 text-xs text-muted max-regular:px-3";

/** A group's line when it has no row while the other has. */
export const GROUP_NONE = "px-4 pbs-1 pbe-3 text-xs text-muted max-regular:px-3";

/** A group's rows: a list without its marks. */
export const ROWS = "m-0 list-none p-0";
export const ROW_ITEM = "border-be border-border last:border-be-0";
/** The popover's title: whole, on more lines when the popover is narrow. */
export const HEAD_TITLE = "min-inline-0 [overflow-wrap:anywhere]";
/**
 * One conversation: a link the row's width, its state's mark beside its words. Its focus ring is
 * drawn inside the row, which the list's scroll would clip outside.
 */
export const ROW = cx(
  "flex min-block-[2.5rem] items-start gap-3 px-4 py-2 text-sm text-inherit no-underline hover:bg-bg focus-visible:outline-offset-[-2px] max-regular:px-3",
  TOUCH,
);
/** The row's words: the title, then its workspace's name under it; the first line centred on the mark. */
export const ROW_TEXT = "flex min-inline-0 flex-1 flex-col gap-[0.1rem] pbs-[0.2rem] leading-[1.35]";
const MARK = "grid inline-[1.5rem] block-[1.5rem] flex-none place-items-center rounded-[50%] text-xs leading-none";
/** The state's mark, readable without colour (⏸, ◐), in the conversation list's tones. */
export const ROW_MARK = {
  "needs-you": cx(MARK, "bg-bad-bg font-bold text-bad-text"),
  working: cx(MARK, "bg-pending-bg text-pending-text"),
} as const;
/** Working's ◐ turns, slowly, and stands still when the person asks for less motion. */
export const ROW_SPIN = "inline-block leading-none animate-[ui-spin_2s_linear_infinite] motion-reduce:animate-none";
/** The title is never cut on its line: it wraps, a long word anywhere, on three lines at most (the whole of it is its `title`). */
export const ROW_TITLE = "line-clamp-3 font-semibold [overflow-wrap:anywhere]";
export const ROW_WORKSPACE = "truncate text-xs text-muted";
/** What a working row waits for ("Waiting for a place"), under its title. */
export const ROW_NOTE = "text-xs text-pending-text";
