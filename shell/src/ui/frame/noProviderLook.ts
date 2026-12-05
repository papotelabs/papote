// The looks of "No AI provider found" (NoProviderDialog.tsx), from the mockup's `np-` rules
// (generic/styles.css).

/** The title's round mark: "!" before a provider is found, "✓" once one is. */
export const NP_MARK = "inline-grid flex-none place-items-center inline-[1.9rem] block-[1.9rem] rounded-[50%] text-md";
export const NP_MARK_WARN = `${NP_MARK} bg-pending-bg text-pending-text`;
export const NP_MARK_OK = `${NP_MARK} bg-ok-bg text-ok-text`;
export const NP_LEAD = "m-0 text-sm text-text";
export const NP_LIST = "m-0 flex list-none flex-col overflow-hidden rounded-md border border-border p-0";
/** Rows dimmed while Detect again runs: they keep the last result. */
export const NP_LIST_BUSY = `${NP_LIST} [&>li]:opacity-55`;
const NP_ROW = "grid grid-cols-[auto_minmax(0,1fr)_auto] items-start gap-x-3 gap-y-1 border-be border-border p-3 last:border-be-0 @max-[30rem]/np:grid-cols-[auto_minmax(0,1fr)]";
export const NP_ROW_PLAIN = `${NP_ROW} bg-surface`;
/** The recommended row (Claude Code), faintly tinted. */
export const NP_ROW_REC = `${NP_ROW} bg-[#fcfbff] dark:bg-surface`;
export const NP_DOT_PLACE = "mbs-[0.45rem]";
export const NP_NAME = "flex flex-wrap items-center gap-x-2 gap-y-[0.2rem] text-sm";
export const NP_KIND = "text-xs text-muted";
export const NP_FOUND = "m-0 mbs-[0.15rem] flex flex-wrap items-baseline gap-x-2 gap-y-[0.2rem] text-sm text-text [overflow-wrap:anywhere]";
export const NP_HOW = "m-0 mbs-[0.15rem] text-xs text-muted [&_.ui-code]:whitespace-nowrap";
export const NP_DOC = "self-center @max-[30rem]/np:col-start-2 @max-[30rem]/np:justify-self-start";
/** The status line: when the check ran, Detecting…, or what the new check found. */
const NP_STATUS = "m-0 flex items-center gap-2 min-block-[1.5rem]";
export const NP_STATUS_PLAIN = `${NP_STATUS} text-xs text-muted`;
export const NP_STATUS_AGAIN = `${NP_STATUS} rounded-sm border border-pending-border bg-pending-bg px-3 py-2 text-sm text-pending-text`;
export const NP_STATUS_DONE = `${NP_STATUS} rounded-sm border border-ok-border bg-ok-bg px-3 py-2 text-sm text-ok-text`;
export const NP_STATUS_BAD = `${NP_STATUS} rounded-sm border border-bad-border bg-bad-bg px-3 py-2 text-sm text-bad-text`;
export const NP_SPIN = "inline-block flex-none inline-[1rem] block-[1rem] animate-spin rounded-[50%] border-2 border-border-strong border-bs-current motion-reduce:animate-none";
export const NP_ENV = "m-0 border-bs border-border pbs-3 text-xs leading-[1.45] text-muted [&_.ui-code]:whitespace-nowrap";
/** Settings link on the left, the buttons on the right: the buttons stay together, the link folds its own words first. */
export const NP_ACTS = "flex flex-wrap items-center gap-x-3 gap-y-2";
/** The Settings link: shrinks and wraps its words before the buttons leave its line. */
export const NP_ACTS_LINK = "min-inline-0 flex-[1_1_9rem]";
/** Continue with the demo and Detect again (or Start): one unit, never split across lines. */
export const NP_ACTS_BUTTONS = "ms-auto flex flex-none items-center gap-2";
/** The dialog's own container, so its rows fold at its width rather than the window's. */
export const NP_BODY = "@container/np flex flex-col gap-3";
