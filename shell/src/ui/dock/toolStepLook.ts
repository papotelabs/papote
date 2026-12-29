// A finished tool call's row and what it opens (ToolStep.tsx), as Tailwind class lists
// (src/styles/tailwind.css). No mockup draws the opened part: it takes the step's look (look.ts's
// STEP) and the code block's (cards/look.ts's CODE_BLOCK).

import { cx } from "../lib/native";

/**
 * The row: the step's chip, its name and buttons on one line; a failure's reason on a line of its
 * own under them, cut to its width (whole in its tooltip).
 */
export const STEP_ROW = cx(
  "flex max-inline-full min-inline-0 flex-wrap items-center gap-x-2 gap-y-[0.1rem] self-start rounded-sm bg-surface-2 px-[0.5rem] py-[0.2rem] text-xs text-muted",
  "[&>.ui-button]:flex-none [&>button:last-child]:flex-none",
);
/**
 * The disclosure: the chevron, the mark and the tool's name, one library button (low emphasis)
 * set flat in the chip: no padding nor fill of its own, the chip's text.
 */
export const STEP_TOGGLE = cx(
  "group/step min-inline-[4rem] flex-[0_1_auto]! gap-[0.4rem]! px-0! py-0! font-normal! text-start text-inherit hover:bg-transparent! hover:text-text",
);
export const STEP_CHEVRON = "inline-block flex-none transition-transform duration-150 group-aria-expanded/step:rotate-90 motion-reduce:transition-none rtl:-scale-x-100";
export const STEP_NAME = "min-inline-0 truncate";
/** A failed call's reason, in the bad tone, cut to one line. */
export const STEP_WHY = "order-last min-inline-0 basis-full truncate text-bad-text";
/** The opened part: the raw id, the input, the result. */
export const STEP_DETAILS = "flex max-inline-full min-inline-0 flex-col gap-2 self-stretch rounded-sm border border-border bg-surface px-3 py-2 text-xs";
export const STEP_PART = "flex min-inline-0 flex-col gap-1";
export const STEP_PART_HEAD = "m-0 flex flex-wrap items-center gap-2 font-semibold text-muted";
export const STEP_ID = "font-mono font-normal text-text [overflow-wrap:anywhere]";
/** An input or a result: the code block's look, scrolled past a height, wrapping long lines. */
export const STEP_TEXT = cx(
  "m-0 max-block-[24rem] overflow-auto rounded-sm bg-code-bg px-3 py-2 font-mono text-[0.7rem] leading-[1.55] whitespace-pre-wrap text-code-text [overflow-wrap:anywhere]",
  "focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent",
);
export const STEP_EMPTY = "m-0 text-muted";
