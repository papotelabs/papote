// The bell, its dropdown and the notification toasts (mockup generic/notifications.html and the
// notifications section of its styles.css), as Tailwind class lists. Each list is written whole,
// for Tailwind to find it here (wiki: UI component guidelines, rule 5).

import type { NotificationKind } from "@bindings/NotificationKind";
import { cx } from "../lib/native";
import { TB_ICON } from "./topbarLook";

/* ---------- The bell in the top bar ---------- */

/** Holds the button and its dropdown; static at compact width so the sheet spans the bar. */
export const BELL_WRAP = "relative inline-flex flex-none max-regular:static";
/** The button and what is drawn on it (the badge, the moon), always placed on the button. */
export const BELL_ANCHOR = "relative inline-flex";
/** The button: muted, its icon in Papote's violet while its dropdown is open (the accent is too near the text's colour to show); a box on hover only (the gear's too, Topbar.tsx). */
export const BELL_BUTTON = cx(
  "text-muted hover:text-text aria-expanded:text-[var(--core)]",
  "[&_.ui-icon]:inline-[1.15rem] [&_.ui-icon]:block-[1.15rem]",
  TB_ICON,
);
/** The unread count on the bell: the accent, red while one entry needs the person. It reaches over the next button (the gear), so it is above that button's hover box. */
const BADGE = cx(
  "pointer-events-none absolute z-1 inset-bs-[-3px] end-[-5px] grid min-inline-[1.05rem] block-[1.05rem] place-items-center rounded-pill border-2 border-surface",
  "px-[3px] text-[0.625rem] leading-none font-extrabold max-regular:inset-bs-[3px] max-regular:end-[1px]",
);
export const BELL_BADGE = { run: cx(BADGE, "bg-accent text-on-accent"), need: cx(BADGE, "bg-need text-white") } as const;
/** The moon while Do not disturb holds. */
export const BELL_MOON = cx(
  "pointer-events-none absolute inset-be-0 start-0 grid inline-[0.95rem] block-[0.95rem] place-items-center rounded-[50%] border border-border bg-surface text-accent-text",
  "max-regular:inset-be-[6px] max-regular:start-[6px] [&_.ui-glyph]:inline-[0.6rem] [&_.ui-glyph]:block-[0.6rem] [&_.ui-glyph]:stroke-[2.4]",
);

/* ---------- The dropdown ---------- */

/** Right edge on the bell's, 25rem wide; at compact width a sheet the bar's width dropping from under it. */
export const POP = cx(
  "absolute end-0 inset-bs-[calc(100%+6px)] z-40 flex inline-[min(25rem,calc(100vw_-_2rem))] max-block-[min(38rem,calc(100vh_-_5rem))] flex-col overflow-hidden",
  "rounded-md border border-border bg-surface shadow-[0_8px_28px_rgb(40_30_10/0.16)]",
  "max-regular:inset-x-0 max-regular:inset-bs-full max-regular:inline-auto max-regular:max-block-[calc(100vh_-_8rem)] max-regular:rounded-t-none max-regular:border-x-0 max-regular:border-bs-0",
  "max-regular:shadow-[0_12px_24px_rgb(40_30_10/0.16),0_0_0_100vmax_rgb(31_29_26/0.35)]",
);
export const POP_HEAD = "flex min-block-[3.25rem] flex-none items-center gap-2 border-be border-border py-2 ps-4 pe-2 max-regular:ps-3 [&_h3]:text-md [&_h3]:font-bold";
export const POP_BODY = "flex min-block-0 flex-1 flex-col overflow-y-auto overscroll-contain";
export const POP_CHIPS = "flex flex-none flex-wrap items-center gap-[0.4rem] border-be border-border px-4 py-3 max-regular:px-3";
/** The workspace filter, a picker chip like the others, at their end; it wraps under them when it does not fit. */
export const POP_WS = "ms-auto";
export const POP_DAY = "sticky inset-bs-0 z-1 flex-none bg-surface px-4 pbs-3 pbe-1 text-xs font-bold text-muted max-regular:px-3";
export const POP_FOOT = "flex flex-none items-center gap-2 border-bs border-border px-3 py-2";
export const POP_EMPTY = "flex flex-col items-center gap-2 px-5 py-6 text-center text-sm text-muted [&_b]:text-md [&_b]:text-text";
export const POP_EMPTY_ICO = "grid inline-[3rem] block-[3rem] place-items-center rounded-[50%] bg-ok-bg text-ok-text [&_.ui-glyph]:inline-[1.4rem] [&_.ui-glyph]:block-[1.4rem]";
export const POP_MORE = "flex justify-center px-4 py-3";

/* ---------- An entry ---------- */

/** One row: the face, then the words, their meta line and actions; in the end column its x, and a dot while unread. */
export const ENTRY = cx(
  "relative grid flex-none grid-cols-[2rem_minmax(0,1fr)] items-start gap-x-3 border-be border-border bg-surface py-3 ps-4 pe-[2.25rem] text-sm leading-[1.4]",
  "last:border-be-0 hover:bg-bg max-regular:ps-3",
  "data-unread:bg-[color-mix(in_srgb,var(--accent-soft)_45%,var(--surface))] data-unread:hover:bg-accent-soft",
);
/** The unread dot, under the x (both centred 1.25rem from the end edge). */
export const ENTRY_DOT = "absolute inset-bs-[2.45rem] end-4 inline-[8px] block-[8px] rounded-[50%] bg-accent";
/**
 * The x that removes the entry, in the end column the dot shares; above the row's own button.
 * Always shown (not on hover only), muted until pointed at.
 */
export const ENTRY_X = "absolute! inset-bs-[0.45rem] end-[0.45rem] z-1 text-muted hover:text-text [&_.ui-icon]:inline-[0.85rem] [&_.ui-icon]:block-[0.85rem]";
export const ENTRY_TEXT = "[overflow-wrap:anywhere] line-clamp-4";
export const ENTRY_ACTS = "relative z-1 mbs-2 flex flex-wrap items-center gap-2";
/**
 * The row's own button, stretched over the whole row: a press anywhere on it opens the entry. The
 * buttons in the row (ENTRY_ACTS, ENTRY_FOLD, ENTRY_X) sit above it; its focus ring is drawn inside the row,
 * which the list's scroll would clip outside. Drawn on the library's Button, its look taken off.
 */
export const ENTRY_HIT = "absolute! inset-0 z-0 cursor-pointer rounded-none! border-0! bg-transparent! p-0! hover:bg-transparent! focus-visible:outline-offset-[-2px]";
/** How a needs-you's card settled (mockup's .nt-done): answered in the ok colour, the others muted. */
export const ENTRY_SETTLED = { answered: "block text-xs text-ok-text", other: "block text-xs text-muted" };
export const ENTRY_FOLD = "relative z-1 self-start mbs-1 -ms-[0.65rem] text-start";
/** The folded entries of one conversation, set in under the row's words. */
export const EARLIER = "bg-bg [&>div]:bg-transparent [&>div]:ps-[calc(var(--space-4)+2rem+var(--space-3))] max-regular:[&>div]:ps-3";

/** The round face by kind: its colour and sign (mockup's .agent-face sm red / plain / blue / alt). */
const FACE = "inline-grid inline-[2rem] block-[2rem] flex-none place-items-center rounded-[50%] text-[0.875rem] [&_.ui-glyph]:inline-[0.95rem] [&_.ui-glyph]:block-[0.95rem]";
export const FACE_OF: Record<NotificationKind, string> = {
  "needs-you": cx(FACE, "bg-bad-bg text-bad-text"),
  notify: cx(FACE, "bg-accent-soft text-accent-text"),
  "turn-finished": cx(FACE, "bg-tint-blue text-[var(--tint-blue-text)]"),
  notice: cx(FACE, "bg-alt-bg text-alt-text"),
  "plugin-updated": cx(FACE, "bg-alt-bg text-alt-text"),
};
/** In a toast, the small face. */
export const TOAST_FACE: Record<NotificationKind, string> = {
  "needs-you": cx(FACE, "inline-[1.55rem] block-[1.55rem] text-[0.75rem] bg-bad-bg text-bad-text"),
  notify: cx(FACE, "inline-[1.55rem] block-[1.55rem] text-[0.75rem] bg-accent-soft text-accent-text"),
  "turn-finished": cx(FACE, "inline-[1.55rem] block-[1.55rem] text-[0.75rem] bg-tint-blue text-[var(--tint-blue-text)]"),
  notice: cx(FACE, "inline-[1.55rem] block-[1.55rem] text-[0.75rem] bg-alt-bg text-alt-text"),
  "plugin-updated": cx(FACE, "inline-[1.55rem] block-[1.55rem] text-[0.75rem] bg-alt-bg text-alt-text"),
};

/* ---------- Toasts ---------- */

/**
 * The stack. At regular width and up, in the corner the person chose: `data-side` (left or right,
 * the window's physical sides on purpose, also right to left) at `--toast-x` from that edge, as
 * wide as `--toast-room`; `data-edge` top, from `--toast-top` (under the shown pane's head on its
 * side, else under the bars), or bottom, above the composer under it or the status bar
 * (`--toast-floor`); toastAnchor.ts measures them, the defaults hold until then. Either way it
 * stays between those two limits and scrolls past them in a short window; its 1rem padding, taken
 * back from its place, keeps the toasts' shadows and entrance out of the scroll's clip. A toast
 * slides in from its side. At compact width full width above the bottom bar, never over a
 * composer (`--toast-floor`).
 */
export const STACK = cx(
  "pointer-events-none fixed z-45 flex flex-col gap-2",
  "regular:inline-[calc(min(23rem,var(--toast-room,calc(100vw_-_2rem)))_+_2rem)] regular:p-4",
  "regular:data-[side=right]:right-[calc(var(--toast-x,1.25rem)_-_1rem)] regular:data-[side=left]:left-[calc(var(--toast-x,1.25rem)_-_1rem)] regular:data-[side=left]:[--toast-from:-1.25rem]",
  "regular:data-[edge=top]:top-[calc(var(--toast-top,4rem)_-_1rem)] regular:data-[edge=bottom]:bottom-[calc(max(calc(1.7rem+var(--space-4)),var(--toast-floor,0px))_-_1rem)]",
  "regular:max-block-[max(9rem,calc(100dvh_-_var(--toast-top,4rem)_-_max(calc(1.7rem+var(--space-4)),var(--toast-floor,0px))_+_2rem))]",
  "regular:overflow-y-auto regular:overscroll-contain regular:[scrollbar-width:thin]",
  "max-regular:inset-x-3 max-regular:inset-be-[max(calc(56px+1.7rem+var(--space-2)),var(--toast-floor,0px))]",
);
/**
 * A toast: a card floating above the page, its kind's colour on the start edge. Its ground is
 * `--raised`, apart from both the page's and the panes' (it blended into a dark pane on
 * `--surface`), with the strong border and the popovers' shadow. Inside it `--surface-2` is
 * `--raised-2`, so the library's buttons and fills (their hover) are a step from its ground as
 * they are from a pane's. Older ones fold to their title on a phone.
 */
const TOAST_BASE = cx(
  "pointer-events-auto relative flex items-start gap-3 overflow-hidden rounded-md border border-s-[3px] border-border-strong bg-raised p-3 text-sm leading-[1.4]",
  "[--surface-2:var(--raised-2)] shadow-pop [overflow-wrap:anywhere] motion-safe:animate-[nt-in_var(--dur-med)_var(--ease-out)]",
  "max-regular:not-last:py-2 max-regular:not-last:[&_[data-fold]]:hidden",
);
/** A finished turn's edge is the muted ink: no tone of its own, yet apart from the card's strong border. */
export const TOAST_EDGE: Record<NotificationKind, string> = {
  "needs-you": cx(TOAST_BASE, "border-s-need"),
  notify: cx(TOAST_BASE, "border-s-accent"),
  "turn-finished": cx(TOAST_BASE, "border-s-muted"),
  notice: cx(TOAST_BASE, "border-s-plug"),
  "plugin-updated": cx(TOAST_BASE, "border-s-plug"),
};
/** A bell entry's toast that a press opens (its conversation, Activity, a link): the pointer says so. */
export const TOAST_OPENS = "cursor-pointer hover:bg-raised-2";
/** A plugin view's own toast (Toasts.tsx), the same card. */
export const VIEW_TOAST = cx(
  TOAST_BASE,
  "items-center border-s-accent data-[tone=success]:border-s-ok-text data-[tone=warning]:border-s-pending-text data-[tone=danger]:border-s-bad-text",
);
export const TOAST_TEXT = "[overflow-wrap:anywhere] line-clamp-3";
export const TOAST_ACTS = "mbs-2 flex flex-wrap items-center gap-2";
/** The draining bar of a timed toast, stopped while held. */
export const TOAST_TIMER = "absolute inset-x-0 inset-be-0 block-[3px] bg-raised-2";
/** Its length is the toast's own, set inline (`animation-duration`): the time is the person's. */
export const TOAST_DRAIN =
  "block block-full bg-border-strong animate-[nt-drain_10000ms_linear_forwards] data-paused:[animation-play-state:paused]";
/** The shell's own toast (the dev loop's failed rebuild), the same card, its tone on the start edge. */
export const APP_TOAST = cx(
  TOAST_BASE,
  "border-s-accent data-[tone=success]:border-s-ok-text data-[tone=warning]:border-s-pending-text data-[tone=danger]:border-s-bad-text",
);
/** Its detail line: code, as the mockup's `.code`. */
export const APP_TOAST_DETAIL = "rounded-sm bg-raised-2 px-2 py-1 font-mono text-xs [overflow-wrap:anywhere]";
/** The `!` mark before a failure's title (mockup restart-request, `.rr-fail-ico`). */
export const APP_TOAST_MARK = "grid inline-[2rem] block-[2rem] flex-none place-items-center rounded-[50%] bg-bad-bg font-bold text-bad-text";
