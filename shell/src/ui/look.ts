// What the screens share, as Tailwind class lists (src/styles/tailwind.css): the helpers base.css
// and extra.css held for every screen (a notice, a loading line, a list row's name and meta lines,
// a badge, a workspace avatar). A look one screen alone uses stays in that screen's look.ts; the
// library's controls (ui/lib) carry their own. Each list is written whole, for Tailwind to find it.
// One-utility helpers (`muted`, `xs`, `spacer`) became their utility (`text-muted`, `text-xs`,
// `flex-1`) where they stood.

import { cx } from "./lib/native";

/** A list row's words: its name, then its meta lines, beside an icon or a control. */
export const NMAIN = "flex min-inline-0 flex-1 flex-col gap-[0.2rem] leading-[1.35]";
/** A row's second line: small and muted. Code in it keeps its size (`font-mono` alone). */
export const NMETA = "text-xs text-muted";

/** Something to know, in the pending tint: a refusal's reason, a warning. */
export const NOTICE = "rounded-sm border border-pending-border bg-pending-bg px-3 py-2 text-sm text-pending-text";
/** Plain information, in the neutral surface tint: nothing wrong, nothing to do. */
export const NOTICE_INFO = "rounded-sm border border-border bg-surface-2 px-3 py-2 text-sm text-muted";
/** Something that went wrong, in the bad tint. */
export const NOTICE_BAD = "rounded-sm border border-bad-border bg-bad-bg px-3 py-2 text-sm text-bad-text";
/** What went wrong in a whole view, in its place: the notice, set in from the view's edges. */
export const VIEW_ERROR = "m-4 rounded-sm border border-bad-border bg-bad-bg px-3 py-2 text-sm text-bad-text";
/** A form's or an action's error line. */
export const FORM_ERROR = "text-xs text-bad-text";

/** "Loading…", in place of what loads; the tangram loader (its `tg-loader` mark) before its words. */
export const LOADING_LINE = "p-4 text-sm text-muted has-[>.tg-loader]:flex has-[>.tg-loader]:items-center has-[>.tg-loader]:gap-2";

/** Something running, in a list or a line: a green dot with a halo. */
export const DOT_RUN = "inline-block inline-[8px] block-[8px] flex-none rounded-[50%] bg-run shadow-[0_0_0_3px_var(--run-soft)]";

/* ---------- Badges: a small pill of state or origin ---------- */

const BADGE_BASE = "inline-block rounded-pill px-[0.45rem] py-[0.05rem] text-xs font-semibold whitespace-nowrap";
export const BADGE = cx(BADGE_BASE, "bg-surface-2 text-muted");
/** Papote's own (a core card). */
export const BADGE_CORE = cx(BADGE_BASE, "bg-accent-soft text-accent-text");
/** A plugin's. */
export const BADGE_PLUG = cx(BADGE_BASE, "bg-alt-bg text-alt-text");
export const BADGE_OK = cx(BADGE_BASE, "bg-ok-bg text-ok-text");
export const BADGE_BAD = cx(BADGE_BASE, "bg-bad-bg text-bad-text");

/** Where a card or a pane comes from: a plugin's name, in the plugin colour. */
export const FROM = "text-xs font-semibold text-plug";

/* ---------- Icons beside a name ---------- */

/** A plugin's mark in a row: a small framed square. */
export const PLUG_ICO = "inline-grid inline-[1.6rem] block-[1.6rem] flex-none place-items-center rounded-[0.45rem] border border-border bg-surface text-[0.9rem]";

const WS_ICO = "inline-grid inline-[1.3rem] block-[1.3rem] flex-none place-items-center rounded-[0.4rem] text-[0.75rem]";
/** No workspace: an empty dashed square. */
export const WS_ICO_NONE = cx(WS_ICO, "border-[1.5px] border-dashed border-border-strong bg-transparent");
/** The same, inside a line of small text. */
export const WS_ICO_NONE_SM =
  "inline-grid inline-[1.25rem] block-[1.25rem] flex-none place-items-center rounded-[0.3rem] border-[1.5px] border-dashed border-border-strong bg-transparent text-[0.75rem] align-[-0.2em]";

/* ---------- A dialog's choices, stacked: each a button and what it does ---------- */

/** The list: its own container, two columns from 26rem (a dialog is narrower than the window). */
export const CHOICES = "@container/choices flex flex-col gap-2";
export const CHOICE = cx(
  "grid grid-cols-[9.5rem_minmax(0,1fr)] items-center gap-3 [&_.ui-button]:justify-center",
  "@max-[26rem]/choices:grid-cols-[minmax(0,1fr)] @max-[26rem]/choices:gap-1",
);
