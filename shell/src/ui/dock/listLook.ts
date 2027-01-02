// The conversation list's look (mockup: conversations/list-redo/1, State-first rows), as Tailwind
// class lists. The panel is the `dock` container (look.ts's DOCK): the narrow rules read its width,
// never a row's own, so a long list adds no observer (frontend performance principles). Under
// 22rem the head turns the sort and the tag picker into icon buttons and the cost leaves the rows.
// Each list is written whole, for Tailwind to find it here.

import { cx } from "../lib/native";

/** The list (a SelectList, which draws its rows and group labels): its place in the panel. */
export const CLIST = "flex-1 px-2 pbs-0 pbe-3";
export const CLIST_COUNT = "font-medium tracking-[0] normal-case";

/* ---------- The head and its tools ---------- */

/**
 * The list's head (look.ts's DOCK_HEAD and this): its gaps narrow under 19rem; under 17.5rem, and
 * on a phone under 22rem, where its touch-sized buttons leave no room, the title is read, not shown
 * (the panel and the phone's tab bar name the view).
 */
export const LIST_HEAD = cx(
  "@max-[19rem]/dock:gap-1 @max-[17.5rem]/dock:[&>:is(h1,h2)]:sr-only",
  "max-regular:@max-[22rem]/dock:[&>:is(h1,h2)]:sr-only",
);
/** What the head shows only from 22rem (the sort with its words), and only under it (the icon buttons). */
export const HEAD_WIDE = "contents @max-[22rem]/dock:hidden";
export const HEAD_NARROW = "hidden @max-[22rem]/dock:contents";
/** The list header's magnifying glass (ListTools.tsx's SearchToggle): pressed, as an icon toggle that is on, while the search shows. */
export const SEARCH_TOGGLE = "aria-expanded:border-border-strong aria-expanded:bg-surface-2";
/** The list's tools (mockup: .tools): the search, while open, above the row of state marks. */
export const LIST_TOOLS = "flex flex-none flex-col gap-2 border-be border-border px-3 py-2";
/** The search's pill (mockup: .search; Marketplace's SEARCH, smaller): it draws the frame and the focus ring, the library field inside it none. */
export const LIST_SEARCH = cx(
  "flex min-inline-0 items-center gap-2 rounded-pill border border-border-strong bg-surface px-[0.75rem] py-[0.3rem] text-sm",
  "focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-accent focus-within:outline-solid",
  "[&_.sico]:inline-[1rem] [&_.sico]:block-[1rem] [&_.sico]:text-muted",
  "[&_.ui-text-field]:min-block-0 [&_.ui-text-field]:min-inline-0 [&_.ui-text-field]:flex-1 [&_.ui-text-field]:rounded-none [&_.ui-text-field]:border-0",
  "[&_.ui-text-field]:bg-transparent [&_.ui-text-field]:p-0 [&_.ui-text-field]:[font:inherit] [&_.ui-text-field]:outline-none",
);
/** One row of state marks, each its mark and count; the tag picker at its end from 22rem. */
export const LIST_CHIPS = "m-0 flex min-inline-0 flex-wrap items-center gap-1 border-0 p-0";
/** A mark's count, in the text's colour (mockup: .fc b). */
export const MARK_COUNT = "font-semibold";
/** The tag picker at the marks' end, from 22rem (under it, the head's icon button). */
export const TAGS_END = "ms-auto @max-[22rem]/dock:hidden";
/** While the list is filtered: how many rows are left, then Clear at the line's end. */
export const LIST_FILTERED = "flex min-inline-0 items-center justify-between gap-2 text-xs text-muted";
export const CLIST_FOOT = "flex flex-none items-center gap-2 border-bs border-border bg-bg px-3 py-2";

/* ---------- A row ---------- */

/**
 * A row's content, inside the list's row; an ended conversation reads quieter, its chip says – Ended.
 * A conversation that needs you has a bar in the bad tone along its start, in the row's padding.
 */
export const CROW = cx(
  "relative flex min-inline-0 flex-1 items-start gap-[0.625rem] data-[state=ended]:text-muted",
  "data-[state=needs-you]:before:absolute data-[state=needs-you]:before:inset-y-0 data-[state=needs-you]:before:start-[-0.45rem]",
  "data-[state=needs-you]:before:inline-[3px] data-[state=needs-you]:before:rounded-pill data-[state=needs-you]:before:bg-bad-text data-[state=needs-you]:before:content-['']",
);
/**
 * One nesting level's indent: the agent icon's width. No row reserves a gutter, so every top-level
 * row's icon starts at the same edge, with or without children.
 */
export const CROW_STEP_REM = 1.5;
/** Where a level's guide line stands from that level's edge: under the centre of its agent icon (1.5rem wide). */
export const CROW_GUIDE_REM = 0.75;
/**
 * A nested row's guide lines, one per level above it (mockup: `.kids`): 1px in the strong border's
 * colour. The list is flat (SelectList), so each row draws its own stretch of every line, reaching
 * through its row's padding and border and the gap above it (SelectList's ITEM and LIST) to meet
 * the row before's.
 */
export const CROW_GUIDE = "pointer-events-none absolute inset-bs-[calc(-0.55rem_-_3px)] inset-be-[calc(-0.55rem_-_1px)] inline-[1px] bg-border-strong";
export const CROW_MAIN = "flex min-inline-0 flex-1 flex-col gap-[3px] leading-[1.3]";
/** Line 1: the title, then the time at the end. */
export const CROW_TOP = "flex min-inline-0 items-start gap-2";
/** The title wraps to two lines before it is cut, so a long title still reads. */
export const CROW_TITLE = "min-inline-0 flex-1 line-clamp-2 text-sm font-semibold break-words";
export const CROW_TITLE_ENDED = "min-inline-0 flex-1 line-clamp-2 text-sm font-medium break-words";
export const CROW_WHEN = "flex-none pbs-[1px] text-xs whitespace-nowrap text-muted";
/** Line 2: the state, who, the folder; the fold toggle and the cost at its end. */
export const CROW_LINE = "flex min-inline-0 items-center gap-[0.375rem] text-xs text-muted";
/**
 * The agent then the model, one line high: the agent's name is cut with an ellipsis when it alone
 * is too long; the model, never cut, wraps out of sight when it does not fit whole beside it.
 */
export const CROW_WHO = "flex min-inline-0 flex-wrap overflow-hidden leading-[1.3] block-[1.3em]";
export const CROW_AGENT = "min-inline-0 truncate";
export const CROW_MODEL = "flex-none whitespace-nowrap ps-[0.3em]";
/** The working folder's icon, the branch in its tooltip. */
export const CROW_FOLDER = "flex flex-none [&_.ui-icon]:inline-[0.875rem] [&_.ui-icon]:block-[0.875rem]";
export const CROW_GAP = "flex-1";
/** A parent's fold toggle; a click on it is its own. */
export const CROW_FOLD = "flex flex-none";
/** The cost, at the line's end from 22rem; under it, the row's tooltip says it. */
export const COST = "flex-none text-xs text-muted tabular-nums whitespace-nowrap @max-[22rem]/dock:sr-only";
/** Line 3, when there are any: the tags and the plugins' pills, one line; those that do not fit wrap out of sight. */
export const CROW_PILLS = "flex max-block-[1.25rem] min-inline-0 flex-wrap gap-1 overflow-hidden";
