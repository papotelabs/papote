// The terminal widget's look (`ui-terminal`; wiki: Terminal widget, "Look"), as Tailwind class
// lists (src/styles/tailwind.css), each written whole. The screen's colours are xterm's theme
// (theme.ts, from the `--term-*` tokens); these lists draw the frame and the notes over it.

import { cx } from "../ui/lib/native";

/**
 * The widget: a definite height, so a view's stack does not size it to its content (as the log);
 * in a tab's main area it takes the room left (viewLook.ts). Its own container.
 */
export const TERM = cx(
  "ui-terminal @container/term relative m-0 flex min-block-[12rem] block-[70dvh] min-inline-0 flex-col overflow-clip",
  "rounded-sm border border-border bg-term-bg",
);
/** The box xterm draws in, padded off the frame; the focus ring is drawn inside, on the frame. */
export const TERM_HOST = cx(
  "relative min-block-0 min-inline-0 flex-1 overflow-hidden ps-[0.5rem] pbs-[0.25rem]",
  "has-[textarea:focus-visible]:shadow-[inset_0_0_0_2px_var(--accent)]",
);
/** While the snapshot paints: kept off screen, so there is no scroll flicker. */
export const TERM_HOST_HIDDEN = "invisible";
/** A viewer draws the holder's size: scroll bars when its box is smaller. */
export const TERM_HOST_VIEWER = "overflow-auto";
/** A note over the screen (no session, connecting, refused, disconnected). */
export const TERM_NOTE = "absolute inset-0 z-2 flex flex-col items-center justify-center gap-3 p-4 text-center text-sm text-log-muted bg-term-bg";
/** A thin bar at the top (a viewer) or the bottom (the session ended). */
export const TERM_BAR = "flex flex-none items-center gap-2 border-log-line bg-log-bar px-[0.6rem] py-[0.2rem] text-xs text-log-muted";
export const TERM_BAR_TOP = "border-be";
export const TERM_BAR_BOTTOM = "border-bs";
/** The words of a bar, taking the room its controls leave. */
export const TERM_BAR_TEXT = "m-0 min-inline-0 flex-1";

/**
 * Find's bar, over the screen at the top end (as the editor's), so opening it never resizes the
 * program; the full width on a narrow terminal. Its controls are the log find bar's.
 */
export const TERM_FINDBAR = cx(
  "absolute z-3 inset-bs-[0.35rem] end-[1.3rem] flex max-inline-[calc(100%-2rem)] flex-nowrap items-center gap-[0.25rem]",
  "rounded-sm border border-log-line bg-log-bar px-[0.4rem] py-[0.2rem] font-sans text-xs shadow-pop",
  "@max-[26rem]/term:inset-x-[0.35rem] @max-[26rem]/term:max-inline-none",
);
/** The query: a pill with a glyph, the library's field inside it, bare. */
export const TERM_FIND_FIELD = cx(
  "flex min-inline-0 flex-[1_1_13rem] items-center gap-[0.3rem] rounded-pill border border-log-line bg-log-ground px-[0.5rem] text-log-muted",
  "focus-within:border-log-edge [&_.ui-icon]:inline-[0.85rem] [&_.ui-icon]:block-[0.85rem]",
);
export const TERM_FIND_FIELD_BAD = "border-bad-text!";
export const TERM_FIND_INPUT = cx(
  "min-inline-0 flex-1 rounded-none! border-0! bg-transparent! px-0! py-[0.15rem]! text-xs! text-log-text! shadow-none! outline-none!",
  "placeholder:text-log-muted max-regular:min-block-[36px]!",
);
/** The count never shrinks nor wraps: a long error (a bad regular expression) is clipped to its box with an ellipsis. */
export const TERM_FIND_COUNT = "flex-none min-inline-[4.2rem] max-inline-[8rem] truncate whitespace-nowrap px-[0.35rem] tabular-nums text-log-text";
export const TERM_FIND_COUNT_BAD = "flex-none min-inline-[4.2rem] max-inline-[8rem] truncate whitespace-nowrap px-[0.35rem] text-log-ansi-1";
/** The bar's icon buttons keep 44 px on a phone, and never shrink under the query. */
export const TERM_FIND_BUTTON = "flex-none max-regular:inline-[44px]";
/** The widget's polite region: the person's own actions (find counts), read and never shown. */
export const TERM_LIVE = "sr-only";
/** The screen under the bars: xterm's box, and find's bar placed over it. */
export const TERM_SCREEN = "relative flex min-block-0 min-inline-0 flex-1 flex-col";
/** The first lines of a multi-line paste, in the question before it: the code font, scrolled when long. */
export const TERM_PASTE_PREVIEW = cx(
  "m-0 max-block-[10rem] overflow-auto rounded-sm border border-border bg-surface-2 p-2",
  "font-mono text-xs whitespace-pre",
);
export const TERM_PASTE_ACTIONS = "flex items-center justify-end gap-2";
/** A refused paste's note: a short line under the screen (its words are said by the polite region). */
export const TERM_PASTE_NOTE = cx(
  "m-0 flex-none border-bs border-log-line bg-log-bar px-[0.6rem] py-[0.2rem] text-xs text-log-ansi-1",
);
