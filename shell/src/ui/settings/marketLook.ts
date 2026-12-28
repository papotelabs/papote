// Settings › Marketplace's look (mockup: settings-marketplace.html's own <style>, and generic/
// styles.css's search, chips, plugin grid and cards), as Tailwind class lists (src/styles/tailwind.css).
// The browse view (search, chips, cards, empty result), then Advanced's one read-only source row and
// its note, and the Add and Remove confirmation. Narrow layouts follow the page's width (container
// `page`): 35rem is the mockup's, where a card's row and the source row stop fitting.

import { cx } from "../lib/native";

/* ---------- Search and filters ---------- */

export const MK_BROWSE_TOOLS = "flex flex-col gap-2";
/** The first line: the search, then the source and sort selects, which go under it on a narrow page. */
export const MK_TOOLS = "flex flex-wrap items-center gap-2";
/** The search box draws the frame; the library field inside it draws none. */
export const SEARCH = cx(
  "flex min-inline-0 flex-[1_1_12rem] items-center gap-2 rounded-pill border border-border-strong bg-surface px-[0.9rem] py-[0.5rem]",
  "focus-within:outline-2 focus-within:outline-offset-2 focus-within:outline-accent focus-within:outline-solid",
  "[&_.sico]:inline-[1rem] [&_.sico]:block-[1rem] [&_.sico]:text-muted",
  "[&_.ui-text-field]:min-block-0 [&_.ui-text-field]:min-inline-0 [&_.ui-text-field]:flex-1 [&_.ui-text-field]:rounded-none [&_.ui-text-field]:border-0",
  "[&_.ui-text-field]:bg-transparent [&_.ui-text-field]:p-0 [&_.ui-text-field]:[font:inherit] [&_.ui-text-field]:outline-none",
);
/** The second line: the category chips, which wrap among themselves, then Install from folder or zip… at the end. */
export const MK_FILTERS = "flex flex-wrap items-center gap-x-3 gap-y-2";
/** Each select a fixed width, so a longer source name never moves the line; sharing the line on a narrow page. */
export const MK_SELECTS = cx(
  "flex min-inline-0 flex-none items-center gap-2 [&>.ui-select]:inline-[8.125rem] [&>.ui-select]:min-inline-0 [&>.ui-select]:truncate",
  "@max-[30rem]/page:flex-[1_1_100%] @max-[30rem]/page:[&>.ui-select]:inline-auto @max-[30rem]/page:[&>.ui-select]:flex-1",
);
export const CHIPS = "flex min-inline-0 flex-[1_1_14rem] flex-wrap gap-1";
/** Install from folder or zip…, at the line's end, whole. */
export const MK_INSTALL = "ms-auto flex flex-none flex-wrap items-center gap-2";

/* ---------- Results ---------- */

export const MK_RESULTS = "flex flex-col gap-3";
export const MK_COUNT = "flex flex-wrap items-baseline gap-x-3 gap-y-1 [&_b]:text-md";
export const PLUG_GRID = "grid grid-cols-[repeat(auto-fill,minmax(16rem,1fr))] gap-3 @max-[35rem]/page:grid-cols-[minmax(0,1fr)]";

/** Nothing found: dashed, centred. */
export const MK_EMPTY = cx(
  "flex flex-col items-center gap-2 rounded-md border border-dashed border-border-strong bg-surface px-4 py-5 text-center",
  "[&_h2]:text-md [&_h2]:[overflow-wrap:anywhere] [&_p]:m-0 [&_p]:max-inline-[34rem]",
);
export const MK_EMPTY_ACTS = "flex flex-wrap items-center justify-center gap-2";
/** A button drawn as a link inside a sentence: no box, so the words after it follow it closely. */
export const MK_INLINE_LINK = cx(
  "min-block-0! border-0! bg-transparent! px-0! py-0! align-baseline text-[length:inherit]! font-semibold",
  "text-accent-text underline underline-offset-2 hover:bg-transparent!",
);

/* ---------- A plugin's card: its name is the link; its top and description click through too ---------- */

export const MK_CARD = "group/mk flex min-inline-0 cursor-pointer flex-col gap-2 rounded-md border border-border bg-surface p-3 text-sm";
export const MK_TOP = "flex items-start gap-2";
export const MK_ID = "flex min-inline-0 flex-1 flex-col [&_b]:text-md [&_b]:[overflow-wrap:anywhere]";
export const MK_OPEN = cx(
  "font-bold text-inherit no-underline underline-offset-2",
  "group-hover/mk:text-accent-text group-hover/mk:underline focus-visible:text-accent-text focus-visible:underline",
);
export const MK_DESC = "m-0 truncate text-muted";
export const MK_DESC_BAD = "m-0 truncate text-bad-text";
export const MK_META = "flex cursor-auto flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted";
export const MK_FOOT = "mbs-auto flex cursor-auto flex-wrap items-center gap-2 border-bs border-border pbs-2";
export const MK_STATE = "inline-flex min-inline-0 flex-[1_1_8rem] flex-wrap items-center gap-[0.35rem] text-xs text-muted";
export const MK_ACTS2 = "ms-auto flex flex-none gap-1";
/** Why Remove is off, on its own line under the foot. */
export const MK_BLOCKED = "flex-[1_1_100%]";

/** Why Remove is off: the plugins added here that require this one (RequiredByNote). */
export const PLUG_BLOCKED = "m-0 flex items-start gap-[0.35rem] text-xs text-muted [&_.ui-glyph]:mbs-[0.1rem]";

/* ---------- Advanced › Sources ---------- */

export const MK_HEADROW = cx(
  "flex flex-wrap items-end gap-3 [&>div]:flex-[1_1_18rem]",
  // Its natural height at phone width too (the library's 44 px made it a tall pill); disabled until sources have a backend.
  "[&>.ui-button]:min-block-0 [&>.ui-button]:flex-none [&>.ui-button]:self-end",
);
/** The heading a link focuses. */
export const MK_SRC_H = "focus-visible:outline-offset-4";
export const MK_LIST = "m-0 flex list-none flex-col p-0";
export const MK_SRC = cx(
  "grid grid-cols-[auto_minmax(0,1fr)_auto] items-start gap-3 border-bs border-border py-3 first:border-bs-0 first:pbs-0",
  "@max-[35rem]/page:grid-cols-[auto_minmax(0,1fr)]",
);
export const MK_RANK = cx(
  "inline-grid inline-[1.6rem] block-[1.6rem] place-items-center rounded-[50%] border border-border bg-surface-2",
  "text-xs font-bold text-muted tabular-nums",
);
export const MK_MAIN = "flex min-inline-0 [overflow-wrap:anywhere] flex-col gap-[0.3rem]";
export const MK_NAME = "flex flex-wrap items-center gap-2";
export const MK_FACTS = cx(
  "m-0 mbs-[0.2rem] flex flex-wrap gap-x-4 gap-y-[0.3rem] text-xs [overflow-wrap:anywhere]",
  "[&>div]:flex [&>div]:min-inline-0 [&>div]:items-center [&>div]:gap-[0.4rem] [&_dt]:flex-none [&_dt]:whitespace-nowrap [&_dt]:text-muted",
  "[&_dd]:m-0 [&_dd]:min-inline-0 [&_dd]:inline-flex [&_dd]:flex-wrap [&_dd]:items-center [&_dd]:gap-[0.35rem]",
);
export const MK_LOCK = "flex items-start gap-[0.35rem] text-xs text-muted [&_.ui-glyph]:mbs-[0.1rem] [&_code]:font-mono [&_code]:text-[0.95em]";
export const MK_ACTS = "flex items-center gap-1 @max-[35rem]/page:col-start-2 @max-[35rem]/page:flex-wrap";
export const MK_RADIO = "my-3";

/* ---------- The Add and Remove confirmation ---------- */

export const PLUG_PLAN = "flex flex-col gap-2";
/** The dialog's box: its title and its footer stay put, the body between them takes the rest and scrolls. */
export const PLUG_DIALOG = cx(
  "[&>.ui-dialog-in]:min-block-0 [&>.ui-dialog-in]:flex-1",
  "[&>.ui-dialog-in>.ui-dialog-body]:min-block-0 [&>.ui-dialog-in>.ui-dialog-body]:flex-1",
);
/** Add: one height whether the plan loads, shows or failed, so the confirm button never moves. */
export const PLUG_DIALOG_ADD = cx(PLUG_DIALOG, "block-[min(44rem,calc(100%-2*var(--space-5)))]");
/** What scrolls; a hair of padding keeps a focused control's ring inside it, and its own ring inside the dialog. */
export const PLUG_BODY = cx(
  "-m-[3px] flex min-block-0 flex-1 flex-col gap-3 overflow-y-auto overscroll-contain p-[3px]",
  "rounded-sm focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent focus-visible:outline-solid",
);

/* ---------- Advanced › Sources: a saved source's row (mockup: .mk-src, .mk-fp, .dot-run/-stop/-fail) ---------- */

const DOT = "inline-block inline-[8px] block-[8px] flex-none rounded-[50%]";
/** The State line's dot: running, failing, idle (off, not configured, checking). */
export const SRC_DOT = {
  run: cx(DOT, "bg-run shadow-[0_0_0_3px_var(--run-soft)]"),
  fail: cx(DOT, "bg-need"),
  stop: cx(DOT, "bg-border-strong"),
} as const;
/** The State line: its dot beside the first line of words, which wrap beside it. */
export const SRC_STATE = "flex-nowrap! items-baseline! [&>span:last-child]:min-inline-0";
/** A State line with a problem, in the error colour. */
export const SRC_BAD = "text-bad-text";
/** A source turned off: its text dimmed, its controls not. */
export const MK_MAIN_OFF = "opacity-55";
export const MK_ADDR = "text-xs text-muted [overflow-wrap:anywhere]";
export const MK_ADDR_MONO = "font-mono";
/** The fingerprint of a source's root, in groups of four. */
export const MK_FP = "font-mono text-[0.72rem] text-text whitespace-nowrap";
const BADGE_PILL = "inline-block rounded-pill px-[0.45rem] py-[0.05rem] text-xs font-semibold whitespace-nowrap";
/** The origin badge Papote's root grants. */
export const BADGE_ACCENT = cx(BADGE_PILL, "bg-accent-soft text-accent-text");
/** The origin badge another source grants: the name the person gave it. */
export const BADGE_CUSTOM = cx(BADGE_PILL, "bg-custom-bg text-custom-text");
/** "off" beside a source's name. */
export const BADGE_OFF = cx(BADGE_PILL, "bg-alt-bg text-alt-text");
/** The channel's select, as narrow as its words. */
export const MK_CHANNEL = "[&_.ui-select]:inline-auto [&_.ui-select]:min-block-0 [&_.ui-select]:py-0 [&_.ui-select]:text-xs";
/** A row's failure, or the removal's line. */
export const MK_ROW_ERR = "text-xs text-bad-text";
export const MK_STATUS = "flex flex-wrap items-center gap-2 text-xs";

/* ---------- Cards from a source (mockup: .mk-also, .mk-nobadge, .mk-warn, .mk-bad) ---------- */

/** A source that grants no badge: its name, as plain text, where the badge would be. */
export const MK_NOBADGE = "flex-none pbs-[0.1rem] text-xs text-muted";
/** "Also in <source> <version>", "Also available from …". */
export const MK_ALSO = "flex items-center gap-[0.35rem] text-xs text-muted [&_.ui-glyph]:flex-none";
/** "source unreachable" on an installed plugin's state line. */
export const MK_STALE = "text-bad-text";
/** A source's problem above the cards: unreachable or expired in the pending colours. */
export const MK_WARN = cx(
  "flex flex-wrap items-center gap-x-2 gap-y-1 rounded-sm border border-pending-border bg-pending-bg px-3 py-2 text-xs text-pending-text",
  "[&_.ui-glyph]:flex-none",
);
/** Untrusted: refused, in the error colour, never worded as unreachable. */
export const MK_WARN_BAD = cx(MK_WARN, "border-bad-border bg-bad-bg text-bad-text");
/** The notice's link to Advanced › Sources, in its own colour. */
export const MK_WARN_LINK = "min-block-0 border-0 bg-transparent p-0 font-sans text-xs font-semibold text-inherit underline underline-offset-2 hover:bg-transparent";

/* ---------- Plugin updates (mockup: .mk-strip) ---------- */

/** The Updates strip above the cards: the count, the plugins and versions, Update all. */
export const MK_STRIP = cx(
  "flex flex-wrap items-center gap-x-3 gap-y-2 rounded-md border border-border bg-surface-2 px-3 py-2 text-sm",
  "[&_.ui-button]:flex-none [&_.ui-glyph]:flex-none",
);
/** "2 updates", with its bolt. */
export const MK_STRIP_LBL = "inline-flex items-center gap-[0.35rem] font-semibold";
/** A withdrawn version's line in the strip: the pending colours, as a source's notice. */
export const MK_STRIP_WARN = "flex flex-[1_1_100%] items-start gap-[0.35rem] text-xs text-pending-text [&_.ui-glyph]:mbs-[0.1rem]";
/** Update all's line for Papote's own update, set apart above the plugins (`.mk-ua-self`). */
export const MK_UA_SELF = "flex flex-wrap items-center gap-2 rounded-sm border border-border bg-surface-2 px-3 py-2 text-sm [&_.ui-glyph]:flex-none";
/** A withdrawn version on a card's state line or a store page's. */
export const MK_WITHDRAWN = "text-pending-text";

/* ---------- Advanced › Sources: Add a source (mockup: .mk-form, .mk-grid, .mk-inline, .mk-rootpick, .mk-fpbox, .mk-confirm) ---------- */

/** Edit…'s grid (`.mk-edit .mk-grid`): labels in a 7rem column, one column on a phone. */
export const EDIT_GRID = "grid grid-cols-[7rem_minmax(0,1fr)] items-center gap-x-3 gap-y-2 text-sm max-regular:grid-cols-[minmax(0,1fr)] [&>label]:text-muted";
/** `.mk-fixed`: a badge that cannot change, its lock and why. */
export const EDIT_FIXED = "flex flex-wrap items-center gap-2 text-sm";
/** The form under the list: dashed, on the second surface. */
export const ADD_FORM = "flex flex-col gap-3 rounded-md border border-dashed border-border-strong bg-surface-2 px-4 py-3 mbs-3 [&>h3]:m-0 [&>h3]:text-sm";
/** Labels in a 9rem column; one column on a narrow page. */
export const ADD_GRID = cx(
  "grid grid-cols-[9rem_minmax(0,1fr)] items-center gap-x-3 gap-y-2 text-sm [&>label]:text-muted",
  // One column on a narrow page, without the empty cells that kept hints under their field.
  "@max-[35rem]/page:grid-cols-[minmax(0,1fr)] @max-[35rem]/page:[&>span:empty]:hidden",
);
/** A field and what follows it on its line (the badge's preview). */
export const ADD_INLINE = "flex flex-wrap items-center gap-2 [&>.ui-text-field]:min-inline-0 [&>.ui-text-field]:flex-[1_1_14rem]";
/** The address, in a monospace font, as wide as the column. */
export const ADD_ADDR = "[&_.ui-text-field]:font-mono";
/** A select as wide as its words. */
export const ADD_FIT = "justify-self-start";
/** A field's hint or refusal, under it in the second column. */
export const ADD_HINT = "text-xs text-muted";
export const ADD_ERR = "text-xs text-bad-text";
/** The fingerprint to check, and how it was read. */
export const ADD_FPBOX = "flex flex-col items-start gap-[0.3rem] rounded-sm border border-border bg-surface px-3 py-2 text-xs";
/** The fingerprint itself, large enough to compare group by group. */
export const ADD_FP = "font-mono text-[0.85rem] font-semibold tracking-[0.02em] text-text [overflow-wrap:anywhere]";
/** The root file's line under its radio: Choose… and the file's name. */
export const ADD_ROOTFILE = "flex flex-wrap items-center gap-2 pbs-1 text-xs text-muted [&_.ui-button]:min-block-0";
/** The badge's confirmation, in the pending colours. */
export const ADD_CONFIRM = "flex flex-col gap-2 rounded-sm border border-pending-border bg-pending-bg px-3 py-2 text-xs text-pending-text";
/** The form's foot: Other kinds on the start side, Cancel and Add on the end side. */
export const ADD_FOOT = "flex flex-wrap items-center gap-2";
/** "‹ Other kinds": a link-styled button. */
export const ADD_LINK = "min-block-0 border-0 bg-transparent p-0 text-xs text-accent-text underline underline-offset-2 hover:bg-transparent";
