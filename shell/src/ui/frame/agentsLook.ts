// The robot in the top bar and its popover's rows (Agents.tsx, AgentsMenu.tsx, AgentsList.tsx), as
// Tailwind class lists, each written whole for Tailwind to find it here (wiki: UI component
// guidelines, rule 5). The button, its count and the popover's frame are the bell's (bellLook.ts).

import { cx } from "../lib/native";
import { TOUCH } from "./topbarLook";

/** The dot on the robot while a conversation needs the person: at its top end, in the need tone, still. */
export const AGENTS_NEED =
  "pointer-events-none absolute inset-bs-[-1px] end-[-3px] inline-[0.6rem] block-[0.6rem] rounded-[50%] border-2 border-surface bg-need max-regular:inset-bs-[7px] max-regular:end-[5px]";

/**
 * The dot on the robot while a conversation works and none needs the person: at its bottom end.
 * It pulses only where motion is welcome.
 */
export const AGENTS_DOT = cx(
  "pointer-events-none absolute inset-be-[-1px] end-[-3px] inline-[0.6rem] block-[0.6rem] rounded-[50%] border-2 border-surface bg-pending-text",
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
/**
 * One conversation: a link the row's width, its state's mark, its title, then its workspace. Its
 * focus ring is drawn inside the row, which the list's scroll would clip outside.
 */
export const ROW = cx(
  "flex min-block-[2.5rem] items-center gap-3 px-4 py-2 text-sm text-inherit no-underline hover:bg-bg focus-visible:outline-offset-[-2px] max-regular:px-3",
  TOUCH,
);
const MARK = "grid inline-[1.5rem] block-[1.5rem] flex-none place-items-center rounded-[50%] text-xs leading-none";
/** The state's mark, readable without colour (⏸, ◐), in the conversation list's tones. */
export const ROW_MARK = {
  "needs-you": cx(MARK, "bg-bad-bg font-bold text-bad-text"),
  working: cx(MARK, "bg-pending-bg text-pending-text"),
} as const;
/** Working's ◐ turns, slowly, and stands still when the person asks for less motion. */
export const ROW_SPIN = "inline-block leading-none animate-[ui-spin_2s_linear_infinite] motion-reduce:animate-none";
export const ROW_TITLE = "min-inline-0 flex-1 truncate font-semibold";
export const ROW_WORKSPACE = "max-inline-[40%] flex-none truncate text-xs text-muted";
