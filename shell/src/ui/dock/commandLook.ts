// A command result in the conversation (CommandStep) and its full output (OutputViewer), as
// Tailwind class lists (src/styles/tailwind.css). No mockup draws them: they take the step's look
// (look.ts's STEP) and the code block's (cards/look.ts's CODE_BLOCK).

import { cx } from "../lib/native";

/** The step of a command: wraps on a narrow panel, the command line cut rather than the chips. */
export const CMD_STEP = cx(
  "flex max-inline-full flex-wrap items-center gap-x-2 gap-y-1 rounded-sm bg-surface-2 px-[0.5rem] py-[0.25rem] text-xs text-muted",
  "self-start",
);
/** The command line, as it ran (never through a shell). */
export const CMD_LINE = "min-inline-0 max-inline-full truncate font-mono text-[0.7rem] text-text";
const CHIP = "inline-flex flex-none items-center rounded-pill border px-[0.45rem] text-[0.66rem] leading-[1.6] font-semibold whitespace-nowrap";
/** The exit code, by tone: 0 passes, anything else fails, none (a timeout) is neutral. */
export const EXIT_CHIP = {
  ok: cx(CHIP, "border-ok-border bg-ok-bg text-ok-text"),
  bad: cx(CHIP, "border-bad-border bg-bad-bg text-bad-text"),
  none: cx(CHIP, "border-border-strong bg-surface text-muted"),
} as const;
/** Whether the model got the output compacted. */
export const COMPACT_CHIP = cx(CHIP, "border-border bg-surface font-medium text-muted");

/** The full output: a head line, the lines, the paging. */
export const OUT_HEAD = "flex flex-wrap items-center gap-2 text-xs text-muted";
export const OUT_TEXT =
  "m-0 max-block-[60vh] min-block-[6rem] overflow-auto rounded-sm bg-code-bg px-3 py-2 font-mono text-[0.7rem] leading-[1.55] whitespace-pre text-code-text";
export const OUT_BODY = "flex min-inline-0 flex-col gap-3";
export const OUT_FOOT = "flex flex-wrap items-center gap-2";
