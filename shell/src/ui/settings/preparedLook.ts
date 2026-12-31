// Settings › Prepared conversations' look (wiki: Prepared conversations › Screens › 3, 3b and 4;
// mockup generic/styles.css `.pc-*`), as whole Tailwind class lists. Narrow layouts follow the
// page (`@…/page`).

import { cx } from "../lib/native";

/** The list's card: rows edge to edge, groups' heads on a tint. */
export const PC_LIST = "flex flex-col overflow-hidden rounded-md border border-border bg-surface";
/** A group's head: its name in capitals, then a muted note. */
export const PC_GROUP = "flex flex-wrap items-baseline gap-2 border-be border-bs border-border bg-surface-2 px-4 py-2 text-xs text-muted first:border-bs-0 @max-regular/page:px-3";
export const PC_GROUP_NAME = "text-xs font-bold text-text";

const ROW_BASE = cx(
  "grid grid-cols-[2rem_minmax(0,1fr)_auto] items-center gap-3 border-be border-border px-4 py-3 last:border-be-0",
  "@max-[35rem]/page:grid-cols-[2rem_minmax(0,1fr)] @max-[35rem]/page:[&>[data-part=acts]]:col-span-full @max-regular/page:px-3",
);
export const PC_ROW = ROW_BASE;
/** A hidden preset, or one whose plugin is gone: dimmed. */
export const PC_ROW_OFF = cx(ROW_BASE, "[&>:not([data-part=acts])]:opacity-60");

/** The preset's icon on a tinted square. */
export const PC_ICO = "grid inline-[2rem] block-[2rem] place-items-center rounded-[0.55rem] bg-accent-soft text-accent-text [&_svg]:inline-[1rem] [&_svg]:block-[1rem]";
export const PC_MAIN = "flex min-inline-0 flex-col gap-[0.15rem]";
export const PC_NAME = "flex flex-wrap items-center gap-2 text-sm [&>b]:font-semibold";
/** The template on one line, cut with an ellipsis. */
export const PC_TPL = "overflow-hidden font-mono text-xs leading-[1.4] text-ellipsis whitespace-nowrap text-muted";
export const PC_META = "flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted";
export const PC_FLAG = "m-0 text-xs text-pending-text";
export const PC_ACTS = "flex flex-wrap items-center gap-1";

/** A place's pill. */
export const PC_PLACE = "inline-flex items-center rounded-pill border border-border bg-surface px-[0.4rem] text-xs whitespace-nowrap text-text";
/** "changed by you". */
export const PC_MOD = "rounded-pill bg-pending-bg px-[0.4rem] text-xs font-semibold text-pending-text";
/** "hidden", and the source of a row. */
export const PC_TAG = "rounded-pill border border-border bg-surface-2 px-[0.4rem] text-xs font-semibold text-muted";

/** The filter chips. */
export const PC_CHIPS = "flex flex-wrap gap-2";

/** The wand switches' card and one place's row. */
export const PC_WAND_CARD = "flex flex-col gap-2 rounded-md border border-border bg-surface p-4 @max-regular/page:p-3 [&_h2]:text-md";
export const PC_WAND_ROW = "flex flex-wrap items-center justify-between gap-2 border-bs border-border pbs-2 text-sm first-of-type:border-bs-0";

/* ---------- The editor ---------- */

export const PC_EDIT = "flex min-inline-0 max-inline-[52rem] flex-col gap-4";
/** The plugin's note above the form. */
export const PC_PLUGNOTE = "flex items-start gap-2 rounded-sm bg-alt-bg px-3 py-2 text-xs text-alt-text [&_svg]:mbs-[0.15rem]";
export const PC_CARD = "flex flex-col gap-4 rounded-md border border-border bg-surface p-4 @max-regular/page:p-3";
/** Labels on the left, fields on the right; one column on a narrow page. */
export const PC_FORM = "grid grid-cols-[9rem_minmax(0,1fr)] items-start gap-x-4 gap-y-3 @max-[35rem]/page:grid-cols-[minmax(0,1fr)] @max-[35rem]/page:gap-y-1";
export const PC_LBL = "pbs-[0.4rem] text-sm font-semibold [&>small]:block [&>small]:text-xs [&>small]:font-normal [&>small]:text-muted @max-[35rem]/page:pbs-2";
/** A field and its error under it; a field at fault (`aria-invalid`) framed in the error colour. */
export const PC_FIELD = cx(
  "flex min-inline-0 flex-col gap-2 [&_.ui-text-field]:inline-full [&_.ui-select]:inline-full",
  "[&_:is(.ui-text-field,.ui-select)[aria-invalid=true]]:border-bad-text",
);
export const PC_ICONS = "flex flex-wrap gap-1";
/** An icon choice; the chosen one (`aria-pressed`) ringed. */
export const PC_ICON_BTN = "border border-border aria-pressed:border-accent aria-pressed:bg-accent-soft aria-pressed:text-accent-text";
export const PC_SETUP = "grid grid-cols-2 gap-x-3 gap-y-2 @max-[35rem]/page:grid-cols-1 [&_.ui-field]:min-inline-0";
/** One select of the setup and its error under it. */
export const PC_SETUP_CELL = "flex min-inline-0 flex-col gap-1";
/** The prompt's box: the text area, then the Insert bar; framed in the error colour when the prompt is at fault. */
export const PC_TPL_BOX = "flex flex-col overflow-hidden rounded-sm border border-border-strong bg-surface focus-within:border-accent has-[[aria-invalid=true]]:border-bad-text";
export const PC_TPL_AREA = "min-block-[6.5rem] rounded-none border-0 font-mono leading-[1.55] focus-visible:outline-none";
export const PC_PH_BAR = "flex flex-wrap items-center gap-1 border-bs border-border bg-surface-2 p-2 text-xs text-muted";
export const PC_FACTS = "flex flex-wrap items-baseline gap-x-[0.6rem] gap-y-1 text-xs text-muted [&_b]:text-text [&_code]:font-mono [&_code]:text-text";
export const PC_ERR = "m-0 text-xs text-bad-text";
/** The badges of a row: its places, its variables. */
export const PC_BADGES = "flex flex-wrap items-center gap-1";
/** The prompt and the inputs side by side; one under the other on a narrow page. */
export const PC_SPLIT = "grid grid-cols-[minmax(0,3fr)_minmax(0,2fr)] items-start gap-4 @max-[48rem]/page:grid-cols-[minmax(0,1fr)]";
export const PC_COLUMN = "flex min-inline-0 flex-col gap-2";
/** A section's head: its title, then its button at the end. */
export const PC_SECTION_HEAD = "flex flex-wrap items-center justify-between gap-2 [&_h3]:m-0 [&_h3]:text-sm [&_h3]:font-semibold";
/** The prompt's label and what it says of sending. */
export const PC_PROMPT_LBL = "text-sm font-semibold [&>small]:ms-1 [&>small]:text-xs [&>small]:font-normal [&>small]:text-muted";
/** The template's check: an error, or a check that could not run, with its actions under it. */
export const PC_CHECK = "flex flex-col gap-1 [&_b]:font-semibold";
export const PC_CHECK_ACTS = "flex flex-wrap gap-2 pbs-1";
/** The inputs' list: one row per input, the open one's editor under it. */
export const PC_INPUTS = "flex flex-col overflow-hidden rounded-sm border border-border";
/**
 * An input's row, for a column as narrow as ~270 px: `input.<name>`, its label under it and its
 * type and default under that, each cut with an ellipsis (its whole text in a title) and never
 * over another; Edit and Remove beside them.
 */
export const PC_INPUT_ROW = "grid grid-cols-[minmax(0,1fr)_auto] items-center gap-2 border-be border-border px-3 py-2 text-sm last:border-be-0";
export const PC_INPUT_TEXT = "flex min-inline-0 flex-col [&>*]:min-inline-0 [&>*]:truncate [&_code]:font-mono [&_code]:text-xs";
export const PC_INPUT_EDIT = "flex flex-col gap-2 border-be border-border bg-surface-2 p-3 last:border-be-0 [&_.ui-text-field]:inline-full";
export const PC_INPUT_PAIR = "grid grid-cols-2 gap-2 @max-[35rem]/page:grid-cols-1";
/** The env variable's name asked before it is inserted. */
export const PC_ENV_ASK = "flex flex-col gap-2 [&_.ui-text-field]:inline-full";
export const PC_NOTE = "m-0 text-xs text-muted";
export const PC_FOOT = "flex flex-wrap items-center gap-2 border-bs border-border pbs-3";
export const PC_SPACER = "flex-1";
