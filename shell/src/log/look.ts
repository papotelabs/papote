// The log widget's look (`ui-log`; mockup generic/log-*.html, its `lg-` rules), as Tailwind class
// lists (src/styles/tailwind.css). Each list is written whole, for Tailwind to find it here.
// Colours are the `--log-*` tokens (base.css light, theme.css dark), so the theme change is live.
// The widget is its own container (`log`): its marker and dividers span its width, not the rows'.

import { cx } from "../ui/lib/native";

/**
 * The widget: a definite height, so only the log scrolls (a view's stack sizes to its content);
 * in a tab's main area it takes the room left (viewLook.ts).
 */
export const LOG = cx(
  "ui-log @container/log relative flex min-block-[12rem] block-[70dvh] min-inline-0 flex-col overflow-clip",
  "rounded-sm border border-border bg-log-ground text-log-text",
);
/** The toolbar: the widget's own controls at the end. */
export const LOG_BAR = "relative z-4 flex flex-none flex-wrap min-inline-0 items-center gap-[0.3rem] border-be border-log-line bg-log-bar px-[0.5rem] py-[0.2rem] text-xs";
export const LOG_SPACER = "flex-1 min-inline-0";
export const LOG_BODY = "relative flex min-block-0 flex-1";
/** The scroller, `role="log"`: one tab stop. */
export const LOG_SCROLL = cx(
  "relative min-inline-0 flex-1 overflow-auto overscroll-contain font-mono text-[0.76rem] outline-none [tab-size:8]",
  "focus-visible:shadow-[inset_0_0_0_2px_var(--accent)]",
);
/** The rows' box: as tall as every held line, the drawn ones placed in it. */
export const LOG_ROWS = "relative min-inline-full";

/** A row, by density (22 or 28 px, the list's heights). */
export const LOG_ROW: Record<"compact" | "regular", string> = {
  compact: "absolute inset-is-0 flex min-inline-full inline-max block-[22px] leading-[22px] whitespace-pre",
  regular: "absolute inset-is-0 flex min-inline-full inline-max block-[28px] leading-[28px] whitespace-pre",
};
/** A row's ground by level: `error` and `warn` tinted, the gutter with them (it is sticky, so opaque). */
export const LOG_ROW_TONE = {
  error: "bg-log-err-row [&>.log-gut]:[background:linear-gradient(var(--log-err-row),var(--log-err-row)),var(--log-ground)]",
  warn: "bg-log-warn-row [&>.log-gut]:[background:linear-gradient(var(--log-warn-row),var(--log-warn-row)),var(--log-ground)]",
  none: "",
} as const;
/** Every held line selected (Ctrl A). */
export const LOG_ROW_ALL = "[&>.log-x]:bg-accent-soft";
/** The gutter: number, level mark, time; stays at the start edge while the text scrolls sideways. */
export const LOG_GUT = "log-gut sticky inset-is-0 z-1 flex flex-none select-none bg-log-ground";
export const LOG_NUM = "ps-[0.55rem] pe-[0.55rem] flex-none box-border text-end text-log-num tabular-nums";
export const LOG_MARK = "inline-[1.1rem] text-center text-[0.7rem]";
/** Without line numbers the mark is the first thing in the gutter: the room the number's gap would give. */
export const LOG_MARK_EDGE = "ms-[0.6rem]";
export const LOG_MARK_TONE = { error: "text-log-ansi-1", warn: "text-log-ansi-3", none: "" } as const;
export const LOG_TIME = "inline-[5.6rem] pe-[0.7rem] text-log-muted tabular-nums";
/** The line's text. `system` lines are muted and slanted. */
export const LOG_TEXT = "log-x pe-[1.2rem]";
export const LOG_TEXT_SYSTEM = "log-x pe-[1.2rem] italic text-log-muted";
/** The note that ends a cut line. */
export const LOG_CUT = "select-none italic text-log-muted";
export const LOG_HIDDEN = "sr-only select-none";

/**
 * The marker of dropped lines, and a divider: a rule with words across the log's visible width
 * (placed rows cannot be sticky: scrolled far sideways, a rule goes out of view with the start).
 */
const RULE = cx(
  "absolute inset-is-0 flex inline-full items-center gap-[0.6rem] ps-4 pe-[1.2rem] font-sans text-xs text-log-muted select-none",
  "after:flex-1 after:border-bs after:border-log-line after:content-['']",
);
export const LOG_DROPPED = cx(RULE, "before:flex-1 before:border-bs before:border-dashed before:border-log-line before:content-[''] after:border-dashed");
export const LOG_DIVIDER: Record<"neutral" | "success" | "danger", string> = {
  neutral: cx(RULE, "italic before:inline-[2.6rem] before:flex-none before:border-bs before:border-log-line before:content-['']"),
  success: cx(RULE, "font-semibold text-log-ansi-2 before:inline-[2.6rem] before:flex-none before:border-bs before:border-current before:opacity-50 before:content-[''] after:border-current after:opacity-50"),
  danger: cx(RULE, "font-semibold text-log-ansi-1 before:inline-[2.6rem] before:flex-none before:border-bs before:border-current before:opacity-50 before:content-[''] after:border-current after:opacity-50"),
};
export const LOG_RULE_HEIGHT: Record<"compact" | "regular", string> = { compact: "block-[22px]", regular: "block-[28px]" };

/** Jump to latest: placement only, its look is the library button's. */
export const LOG_JUMP = "absolute inset-be-[0.7rem] start-1/2 z-3 -translate-x-1/2 rtl:translate-x-1/2";
/** The empty state, the view's placeholder under the title. */
export const LOG_EMPTY = "pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-[0.35rem] p-4 text-center font-sans text-sm text-log-muted";
export const LOG_EMPTY_TITLE = "font-semibold text-log-text";
export const LOG_STATE = "flex flex-1 items-center justify-center p-4 text-sm text-bad-text";

/** ANSI's sixteen colours as text and as ground (`--log-ansi-0` to `-15`), by index. */
export const ANSI_FG = [
  "text-log-ansi-0", "text-log-ansi-1", "text-log-ansi-2", "text-log-ansi-3", "text-log-ansi-4", "text-log-ansi-5", "text-log-ansi-6", "text-log-ansi-7",
  "text-log-ansi-8", "text-log-ansi-9", "text-log-ansi-10", "text-log-ansi-11", "text-log-ansi-12", "text-log-ansi-13", "text-log-ansi-14", "text-log-ansi-15",
] as const;
export const ANSI_BG = [
  "bg-log-ansi-0", "bg-log-ansi-1", "bg-log-ansi-2", "bg-log-ansi-3", "bg-log-ansi-4", "bg-log-ansi-5", "bg-log-ansi-6", "bg-log-ansi-7",
  "bg-log-ansi-8", "bg-log-ansi-9", "bg-log-ansi-10", "bg-log-ansi-11", "bg-log-ansi-12", "bg-log-ansi-13", "bg-log-ansi-14", "bg-log-ansi-15",
] as const;
export const ANSI_BOLD = "font-bold";
export const ANSI_DIM = "opacity-70";
export const ANSI_ITALIC = "italic";
export const ANSI_UNDERLINE = "underline";
export const ANSI_STRIKE = "line-through";
/** Reverse video with the default colours: the ground's colour on the text's. */
export const ANSI_REVERSE_FG = "text-log-ground";
export const ANSI_REVERSE_BG = "bg-log-text";

/** The toolbar's small icon buttons stay round on a phone: the library's 44 px touch height gets a 44 px width. */
export const LOG_TOUCH_SQUARE = "max-regular:inline-[44px]";

// ---- L2: the toolbar's filter and levels, the find bar, the ⋯ menu, links, marks, wrap.

/** A narrow widget (under 36rem) moves these into ⋯; the ⋯ button shows only then. */
export const LOG_WIDE = "@max-[36rem]/log:hidden!";
export const LOG_MORE = "hidden! @max-[36rem]/log:inline-grid!";
/** The filter field and the find field: a pill with a glyph, the library's field inside it, bare. */
export const LOG_FIELD = cx(
  "flex min-inline-[5.5rem] flex-[0_1_13rem] items-center gap-[0.3rem] rounded-pill border border-log-line bg-log-ground px-[0.5rem] text-log-muted",
  "focus-within:border-log-edge @max-[36rem]/log:min-inline-[10rem] @max-[36rem]/log:flex-[1_1_10rem] [&_.ui-icon]:inline-[0.85rem] [&_.ui-icon]:block-[0.85rem]",
);
export const LOG_FIELD_ON = "border-log-edge";
export const LOG_FIELD_BAD = "border-bad-text!";
export const LOG_FIND_FIELD = "flex-[0_1_17rem]";
/** The library's TextField made bare inside {@link LOG_FIELD}. */
export const LOG_INPUT = cx(
  "min-inline-0 flex-1 rounded-none! border-0! bg-transparent! px-0! py-[0.15rem]! text-xs! text-log-text! shadow-none! outline-none!",
  "placeholder:text-log-muted max-regular:min-block-[36px]!",
);
export const LOG_LEVELS = "inline-flex flex-none gap-[0.2rem]";
/** A level chip: the library's Chip, its pressed look tinted for errors and warnings. */
export const LOG_CHIP: Record<"error" | "warn" | "other", string> = {
  error: "aria-pressed:border-log-ansi-1! aria-pressed:bg-log-err-row! aria-pressed:text-log-ansi-1! [&_b]:tabular-nums",
  warn: "aria-pressed:border-log-ansi-3! aria-pressed:bg-log-warn-row! aria-pressed:text-log-ansi-3! [&_b]:tabular-nums",
  other: "[&_b]:tabular-nums",
};
export const LOG_CHIP_GLYPH = "text-[0.7rem]";
/** "44 of 10,000 lines" after the chips while filtered. */
export const LOG_SHOWN = "whitespace-nowrap tabular-nums text-log-text";
export const LOG_SHOWN_OF = "text-log-muted";
/** The Time control: an icon and a word. */
export const LOG_TIME_BUTTON = "flex-none";
/** The ⋯ menu's position is the library Menu's; nothing to add. */

/** The find bar under the toolbar (`role="search"`), as the editor's. */
export const LOG_FINDBAR = "relative z-3 flex flex-none flex-wrap items-center gap-[0.25rem] border-be border-log-line bg-log-bar px-[0.5rem] py-[0.2rem] text-xs";
export const LOG_COUNT = "min-inline-[4.2rem] whitespace-nowrap px-[0.35rem] tabular-nums text-log-text";
export const LOG_COUNT_BAD = "min-inline-[4.2rem] whitespace-nowrap px-[0.35rem] text-log-ansi-1";

/** Find's marks down the scroll bar, the current one stronger. */
export const LOG_MARKS = "pointer-events-none absolute inset-be-[0.25rem] inset-bs-[0.25rem] end-[2px] z-2 inline-[7px]";
export const LOG_MARK_HIT = "absolute start-[1px] end-[1px] block-[2px] rounded-[1px] bg-log-hit-cur opacity-85";
export const LOG_MARK_CUR = "absolute start-[1px] end-[1px] block-[4px] rounded-[1px] bg-log-text";

/** Highlights in a row's text: a find match, the current one, the filter's text. */
export const LOG_HIT: Record<"find" | "current" | "filter", string> = {
  find: "rounded-[2px] bg-log-hit",
  current: "rounded-[2px] bg-log-hit-cur text-log-hit-cur-text! shadow-[0_0_0_1px_var(--log-hit-cur)]",
  filter: "rounded-[2px] bg-log-hit",
};
/** A link: a URL underlined in the link colour; a path dotted, in the text's own colour. */
export const LOG_LINK_URL = "cursor-pointer text-log-link underline underline-offset-2 hover:decoration-solid";
export const LOG_LINK_PATH = "cursor-pointer underline decoration-dotted decoration-log-muted underline-offset-2 hover:decoration-solid hover:decoration-current";
/** The current line (the keyboard's, or the current match's), while the log has the focus or find is open. */
export const LOG_ROW_CUR = "[&>.log-gut]:shadow-[inset_2px_0_0_var(--log-edge)] [&>.log-x]:flex-1 [&>.log-x]:bg-log-cur-row [&>.log-gut]:[background:linear-gradient(var(--log-cur-row),var(--log-cur-row)),var(--log-ground)]";
/** A filtered row after hidden lines: a dashed top edge. */
export const LOG_ROW_GAP = "border-bs border-dashed border-log-muted";
/** Wrap on: rows grow, the text breaks anywhere it must, the gutter no longer sticks. */
export const LOG_ROW_WRAP: Record<"compact" | "regular", string> = {
  compact: "absolute inset-is-0 flex inline-full min-block-[22px] leading-[22px] whitespace-pre-wrap [overflow-wrap:anywhere]",
  regular: "absolute inset-is-0 flex inline-full min-block-[28px] leading-[28px] whitespace-pre-wrap [overflow-wrap:anywhere]",
};
export const LOG_TEXT_WRAP = "min-inline-0 flex-1";
export const LOG_GUT_WRAP = "log-gut flex flex-none self-stretch select-none bg-log-ground";
/** What measures a character of the log's font (the wrap estimate's columns). */
export const LOG_PROBE = "invisible absolute inset-bs-0 inset-is-0 whitespace-pre";
