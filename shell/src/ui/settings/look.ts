// Settings' look (mockup: generic/styles.css and the settings-*.html pages' own <style>), as
// Tailwind class lists (src/styles/tailwind.css). Each list is written whole, for Tailwind to find
// it here. The page's narrow layouts follow the page's own width (container `page`, PageColumn in
// ui/frame/Layout.tsx), as the mockup's do: `@max-regular/page:` is the compact page; the side
// list and its grid switch at 44rem of their own (below). The other widths (60rem, 56rem, 35rem,
// 30rem) are the mockup's, where its two-column rows stop fitting.
//
// The looks the screens share (a notice, a badge, a row's name and meta lines) are ../look.ts's.

import { DISCLOSURE } from "../lib/look";
import { cx } from "../lib/native";
import { CHOICE } from "../look";

/* ---------- Plain pages (Settings and a plugin's store page): the column, its head, its cards ---------- */

/** The page's column (the `<main>`). It fills the work area from its left edge: the mockup's
 *  `.page` is a centred 76rem column, which left wide empty gutters on a wide window. */
export const PAGE = "flex inline-full flex-col gap-5 p-5 @max-regular/page:gap-4 @max-regular/page:px-3 @max-regular/page:py-4";

/** A muted pill beside a heading or a name: "every workspace", "local" (base.css's `badge`, outlined). */
export const BADGE_NON = "inline-block rounded-pill border border-border bg-surface-2 px-[0.45rem] py-[0.05rem] text-xs font-semibold whitespace-nowrap text-muted";
/** A source's kind ("local folder"): outlined, in the code font. */
export const BADGE_KIND = "inline-block rounded-pill border border-border-strong px-[0.45rem] py-[0.05rem] font-mono text-xs font-semibold whitespace-nowrap text-text";

/** A page's heading: its h1 (and a badge or chip beside it), then a muted line. */
export const PAGE_HEAD = cx(
  "[&_h1]:text-xl [&_h1]:leading-[1.2] [&_h1]:tracking-[-0.01em] @max-regular/page:[&_h1]:text-lg",
  "[&_p]:mbs-1 [&_p]:max-inline-[52rem] [&_p]:text-sm [&_p]:text-muted",
);
/** Its first line, the h1 with what sits beside it on the baseline. */
export const PAGE_TITLE = "flex flex-wrap items-baseline gap-2";

/** A category's page, right of the list. */
export const SETTINGS_MAIN = "flex min-inline-0 flex-col gap-4";

/** A section of a page: a bordered box, its h2 and h3 sized. */
const CARD_BASE = "flex flex-col rounded-md border border-border bg-surface p-4 [&_h2]:text-md [&_h3]:text-sm @max-regular/page:p-3";
export const CARD = cx(CARD_BASE, "gap-3");

/* ---------- The Settings frame: the category list, then the page ---------- */
//
// The side list and the grid it stands in switch together at their own width, 44rem of the page
// (SIDE_LIST_BELOW_REM), not at `regular` (48rem): beside the tabs rail and the conversations
// panel, a 1280 px window leaves the page about 46rem, room for the list beside it. Under 44rem (a
// window of about 900 px, a phone) the list becomes rows of pills above the page. Every class of
// these lists writes `@max-[44rem]/page:` (Tailwind needs it whole); test/settingsSideList.test.ts
// checks that none uses `regular` and that the number matches.

/** The page width, in rem, under which the side list becomes rows of pills above the page. */
export const SIDE_LIST_BELOW_REM = 44;

/** Two columns; one under 44rem, the list then rows of pills above the page. */
export const LAYOUT_SIDE = cx(
  "grid grid-cols-[14rem_minmax(0,1fr)] items-start gap-5",
  "@min-[44rem]/page:@max-[60rem]/page:grid-cols-[12rem_minmax(0,1fr)] @max-[60rem]/page:gap-4",
  "@max-[44rem]/page:grid-cols-[minmax(0,1fr)]",
);
/**
 * The search, then the categories with the open one's sub-pages under it. It scrolls on its own,
 * no taller than the page's visible area (the window less the bar and the status bar), with room
 * for the entries' focus ring. Under 44rem it is a column of rows above the page, scrolled
 * away with it: `--toast-nav` tells the toasts to keep clear of it no more (toastAnchor.ts).
 */
export const SIDENAV = cx(
  "@max-[44rem]/page:[--toast-nav:none]",
  "sticky inset-bs-4 -m-1 flex max-block-[calc(100dvh-6.5rem)] flex-col gap-[2px] overflow-y-auto p-1",
  "@max-[44rem]/page:static @max-[44rem]/page:m-0 @max-[44rem]/page:max-block-none @max-[44rem]/page:gap-2 @max-[44rem]/page:overflow-visible @max-[44rem]/page:p-0",
);
/**
 * The categories and the open one's sub-pages. Under 44rem two rows that scroll sideways,
 * each with its thin scrollbar showing there is more: the categories' (SIDENAV_CATS), then under
 * it the sub-pages' (SIDENAV_SUB, placed against this box so the categories' row does not clip it).
 */
export const SIDENAV_TREE = "flex flex-col gap-[2px] @max-[44rem]/page:relative @max-[44rem]/page:has-[[data-category-pages]]:pbe-[3.75rem]";
export const SIDENAV_CATS = "contents @max-[44rem]/page:flex @max-[44rem]/page:flex-row @max-[44rem]/page:gap-2 @max-[44rem]/page:overflow-x-auto @max-[44rem]/page:p-1";
/** The page column, right of the list: the crumb, then the page. */
export const SETTINGS_COL = "flex min-inline-0 flex-col gap-1";
/** Settings' breadcrumb (SettingsCrumbs.tsx): small and muted, the page shown in the text's colour. */
export const CRUMBS = "m-0 flex list-none flex-wrap items-center gap-[0.3rem] p-0 text-xs text-muted";
/** A step after the first: a › before it (a ‹ right to left). */
export const CRUMB_NEXT = "before:me-[0.3rem] before:content-['›'] rtl:before:content-['‹']";
export const CRUMB_LINK = "text-inherit hover:text-text";
export const CRUMB_HERE = "font-semibold text-text [overflow-wrap:anywhere]";
/** Settings › Plugins' count of plugin updates in the left list (wiki: "a badge on Plugins"). */
export const NAV_COUNT = "ms-auto inline-flex min-inline-[1.25rem] justify-center rounded-pill bg-accent px-[0.4rem] text-xs font-semibold text-on-accent";
/** The workspace's name at the end of the Workspace category. */
export const NAV_DETAIL = "ms-auto max-inline-[6rem] truncate text-xs font-normal text-muted @max-[44rem]/page:ms-0";
const SIDENAV_ENTRY = cx(
  "flex items-center gap-2 rounded-sm border-0 bg-transparent px-[0.7rem] text-start text-inherit no-underline",
  "hover:bg-surface-2 aria-[current]:bg-accent-soft aria-[current]:font-semibold aria-[current]:text-accent-text",
  "[&>.ui-glyph]:inline-[1.1em]! [&>.ui-glyph]:block-[1.1em]! [&>.ui-glyph]:flex-none [&>.ui-glyph]:align-[0]!",
  "@max-[44rem]/page:min-block-[40px] @max-[44rem]/page:flex-none @max-[44rem]/page:rounded-sm @max-[44rem]/page:border",
  "@max-[44rem]/page:border-border @max-[44rem]/page:bg-surface @max-[44rem]/page:px-[0.9rem] @max-[44rem]/page:py-0 @max-[44rem]/page:whitespace-nowrap",
  "@max-[44rem]/page:aria-[current]:border-accent @max-[44rem]/page:aria-[current]:bg-accent-soft",
);
/** A category; the open one (`aria-current`) tinted. A pill under 44rem. */
export const SIDENAV_LINK = cx(SIDENAV_ENTRY, "py-[0.45rem] text-sm");
/** The open category's sub-pages, set in from it; under 44rem a row of their own under the categories', scrolled sideways. */
export const SIDENAV_SUB = cx(
  "mbe-1 flex flex-col gap-[2px] ps-4",
  "@max-[44rem]/page:absolute @max-[44rem]/page:inset-x-0 @max-[44rem]/page:inset-be-0 @max-[44rem]/page:mbe-0 @max-[44rem]/page:flex-row",
  "@max-[44rem]/page:gap-2 @max-[44rem]/page:overflow-x-auto @max-[44rem]/page:p-1",
);
/** A sub-page; the one shown (`aria-current`) tinted. */
export const SIDENAV_SUBLINK = cx(SIDENAV_ENTRY, "py-[0.35rem] text-sm");
/** Above the categories: the search box, then "Ask the Settings agent". One row under 44rem. */
export const SIDENAV_TOP = cx(
  "mbe-2 flex flex-col gap-2",
  "@max-[44rem]/page:mbe-0 @max-[44rem]/page:flex-row @max-[44rem]/page:flex-wrap @max-[44rem]/page:items-center",
);
/** The search box: the list's width; what the row has left under 44rem. */
export const SIDENAV_SEARCH = "inline-full @max-[44rem]/page:inline-auto @max-[44rem]/page:min-inline-[10rem] @max-[44rem]/page:flex-1";
/** "Ask the Settings agent": as wide as its words, at the list's start. */
export const SIDENAV_ASK = "self-start @max-[44rem]/page:self-auto";
/** What the search found, in place of the categories: each category with a page found, its pages under it. */
export const SIDENAV_FOUND = "flex flex-col gap-[2px] @max-[44rem]/page:basis-full @max-[44rem]/page:gap-2";
/** One category of them; under 44rem a row that wraps, its name first. */
export const SIDENAV_FOUND_GROUP = "flex flex-col gap-[2px] @max-[44rem]/page:flex-row @max-[44rem]/page:flex-wrap @max-[44rem]/page:items-center @max-[44rem]/page:gap-2";
/** The category's name above its pages found: a heading here, not an entry. */
export const SIDENAV_FOUND_NAME = cx(
  "flex items-center gap-2 px-[0.7rem] py-[0.45rem] text-sm text-muted @max-[44rem]/page:px-0 @max-[44rem]/page:py-0",
  "[&>.ui-glyph]:inline-[1.1em]! [&>.ui-glyph]:block-[1.1em]! [&>.ui-glyph]:flex-none [&>.ui-glyph]:align-[0]!",
);
/** A page found, set in from its category as a sub-page is. */
export const SIDENAV_FOUND_LINK = cx(SIDENAV_SUBLINK, "ms-4 @max-[44rem]/page:ms-0");
/** Its name, and under it the card it was found by. */
export const SIDENAV_FOUND_TEXT = "flex min-inline-0 flex-col";
export const SIDENAV_FOUND_CARD = "text-xs font-normal text-muted [overflow-wrap:anywhere]";
/** "No setting matches", where the categories were. */
export const SIDENAV_NONE = "m-0 block px-[0.7rem] py-[0.45rem] text-sm text-muted @max-[44rem]/page:basis-full @max-[44rem]/page:px-0";

/* ---------- One setting: what it is on the left, its control on the right ---------- */

const SETROW_BASE = cx(
  "grid grid-cols-[minmax(0,1fr)_auto] items-center gap-3 border-bs border-border py-3 text-sm first-of-type:border-bs-0",
  "[&>*>b]:font-semibold",
);
export const SETROW = SETROW_BASE;
/** A row whose control drops below its words on a narrow page. */
export const SETROW_STACK = cx(SETROW_BASE, "@max-[35rem]/page:grid-cols-[minmax(0,1fr)]");

/** A number field with its unit, and its error under it, at the row's end. */
export const WS_FIELD = "flex flex-col items-end gap-1 @max-[35rem]/page:items-start";
export const WS_FIELD_ERROR = "m-0 max-inline-[18rem] text-end text-xs text-bad-text @max-[35rem]/page:text-start";
/** A number field's error as a row of its own under the row's words and field: it never squeezes the label. */
export const WS_ROW_ERROR = "col-span-full -mbs-1 text-end text-xs text-bad-text @max-[35rem]/page:text-start";
/**
 * The currency before a number field and the unit after it, each its own width, so a card's fields
 * line up. A card whose units are longer ("processes (no limit)") widens its unit column for all its
 * rows (`--ws-post`, limitText.ts's `unitColumn`); a unit wraps only where even that is too narrow.
 */
export const WS_PRE = "min-inline-[0.75rem] text-end";
export const WS_POST = "inline-[var(--ws-post,5.5rem)] shrink-0 [overflow-wrap:anywhere]";
export const WS_UNIT = cx(
  "inline-flex items-center gap-2 text-sm text-muted",
  "[&_:is(.ui-text-field,.ui-select)]:inline-[6.5rem] [&_:is(.ui-text-field,.ui-select)]:text-end [&_:is(.ui-text-field,.ui-select)]:tabular-nums",
  "[&_:is(.ui-text-field,.ui-select)[aria-invalid=true]]:border-bad-text",
);
/** A form's buttons and what they said. */
export const WS_ACTIONS = "flex flex-wrap items-center gap-2 [&_p]:m-0";
/**
 * A long form's failed save (a plugin's settings): held at the bottom of the view while the form is
 * on screen, with Investigate; its room kept while it is quiet, so nothing moves. "Saved." is drawn
 * in the row saved instead (SettingRow.tsx). A click goes through it to the row under it, but for
 * its own Investigate button.
 */
export const SAVE_PINNED = cx(
  WS_ACTIONS,
  "pointer-events-none sticky inset-be-3 z-[1] self-start rounded-md border border-border bg-surface-2 px-2 py-1 data-[quiet]:invisible [&_button]:pointer-events-auto",
);
/** Settings › General › Remote backend: its form's fields, one under the other. */
export const RB_FORM = "flex flex-col gap-3";
/** What it said of the last change, beside its buttons. */
export const RB_SAID = "block text-xs text-muted";
/** The status bar's text, as it shows there. */
export const WS_SB = "inline-flex items-center gap-[0.35rem] rounded-sm border border-border bg-surface-2 px-[0.5rem] py-[0.1rem] text-xs whitespace-nowrap text-text";
/** A select of long names (a provider and its model) at a row's end: a set width, never wider than the row. */
export const WS_SELECT_WIDE = "inline-[18rem] max-inline-full";
/** The folder's path, as wide as the card. */
export const WS_FOLDER_FIELD = cx(
  "flex flex-col gap-1",
  "[&_:is(.ui-text-field,.ui-select)]:inline-full [&_:is(.ui-text-field,.ui-select)[aria-invalid=true]]:border-bad-text",
);
export const WS_FOLDER_NOW = "font-mono text-xs text-muted [overflow-wrap:anywhere]";

/** Settings › Experimental: what else a flag needs, under its hint (mockup `.xp-needs`). */
export const XP_NEEDS = "inline-flex items-center gap-[0.35rem] mbs-1 text-xs text-muted";
/**
 * Where a flag's page is in the side list, under its hint: the sentence for on and the one for off
 * share one cell, the other `invisible` (out of reach of Tab and screen readers), so the row is as
 * tall either way.
 */
export const XP_LISTED = "grid mbs-1 text-xs text-muted [&>*]:[grid-area:1/1] [&>[data-shown=false]]:invisible";
/** Where a flag that is off hides something: one quiet dashed line (mockup `.xp-off`). */
export const XP_OFF = "m-0 flex flex-wrap items-center gap-2 rounded-md border border-dashed border-border-strong px-3 py-2 text-sm text-muted [&_.ui-glyph]:flex-none";

/** A card's foot: an icon and a muted line on where it is kept, ruled off. */
export const NOTE_LINE = "flex items-start gap-2 border-bs border-border pbs-2 text-xs text-muted [&_.ui-glyph]:mbs-[0.1rem]";

/* ---------- Advanced: collapsed, its summary saying what is inside ---------- */

/** Grows open and shrinks closed (the library’s DISCLOSURE). */
export const ADV = cx(DISCLOSURE, "group/adv rounded-md border border-border bg-surface");
export const ADV_SUMMARY = cx(
  "flex cursor-pointer list-none flex-wrap items-baseline gap-x-2 gap-y-1 rounded-md px-4 py-3 hover:bg-surface-2 [&::-webkit-details-marker]:hidden",
  "before:inline-block before:inline-[0.8rem] before:text-muted before:transition-transform before:duration-(--panel-dur) before:content-['▸']",
  "group-open/adv:rounded-es-none group-open/adv:rounded-ee-none group-open/adv:before:rotate-90 [&_h2]:text-md",
  "@max-regular/page:min-block-[44px] @max-regular/page:p-3",
);
export const ADV_HINT = "min-inline-0 flex-[1_1_14rem] text-xs text-muted @max-regular/page:basis-full @max-regular/page:ps-[calc(0.8rem+var(--space-2))]";
export const ADV_BODY = "flex flex-col gap-4 border-bs border-border px-4 pbs-3 pbe-4 @max-regular/page:p-3";
/** A group inside Advanced; the next ones ruled off from the one above. */
export const ADV_SEC = "flex flex-col gap-3 [&_h3]:text-sm [&+&]:border-bs [&+&]:border-border [&+&]:pbs-4";

/* ---------- Agents ---------- */

/** The order line: which model runs, the conversation's choice first. */
export const AG_ORDER = "flex flex-wrap items-center gap-[0.3rem] rounded-sm border border-border bg-surface px-3 py-2 text-sm";
export const AG_ORDER_L = "me-[0.2rem] font-semibold";
export const AG_STEP = "rounded-pill bg-surface-2 px-[0.45rem] py-[0.05rem]";
export const AG_STEP_ON = "rounded-pill bg-accent-soft px-[0.45rem] py-[0.05rem] font-semibold text-accent-text";
export const AG_GT = "text-muted";
export const AG_CAPTION = "-mbs-2 text-xs text-muted";
export const AG_CARD = cx(CARD_BASE, "py-2 @max-regular/page:py-2");
const AG_GRID = "grid grid-cols-[minmax(0,1fr)_24rem] gap-4 @max-[56rem]/page:grid-cols-[minmax(0,1fr)]";
export const AG_COLS = cx(
  AG_GRID,
  "border-be border-border py-1 text-xs font-bold text-muted @max-[56rem]/page:hidden",
);
/** A row: closed, its name, its marks and what a new conversation runs on; Details opens it (`data-open`) on the rest (`.ag-fold`, `[data-file]`). */
const AG_ROW_BASE = cx(
  AG_GRID,
  "items-start border-be border-border py-3 last:border-be-0 @max-[56rem]/page:gap-2",
  "[&:not([data-open])_:is(.ag-fold,[data-file])]:hidden",
);
export const AG_ROW = AG_ROW_BASE;
/** A row with a default here: marked at its start. */
export const AG_ROW_SET = cx(AG_ROW_BASE, "-ms-3 ps-3 shadow-[inset_3px_0_0_var(--accent)]");
export const AG_MAIN = "flex min-inline-0 flex-col gap-[0.3rem]";
export const AG_NAME = "flex flex-wrap items-center gap-2 text-sm [&_b]:font-semibold";
export const AG_ID = "font-mono text-xs text-muted";
export const AG_META = "flex flex-wrap gap-x-3 gap-y-[0.2rem] text-xs text-muted";
export const AG_KV = "inline-flex flex-wrap items-center gap-[0.3rem] text-text";
export const AG_K = "text-muted";
/** A group's head: Papote, This workspace, a plugin; its name, then a muted note or folder. */
export const AG_GROUP = "flex flex-wrap items-baseline gap-2 border-be border-border pbs-4 pbe-1 first:pbs-2";
export const AG_GNAME = "text-sm font-bold";
export const AG_GNOTE = "text-xs text-muted";
export const AG_PATH = "rounded-sm bg-surface-2 px-[0.35rem] font-mono text-xs text-muted";
export const AG_DESC = "ag-fold m-0 text-sm text-text";
/** "Own default" beside the name of an agent that has one here, and the Details button at the line's end. */
export const AG_OWN = "rounded-sm bg-accent-soft px-[0.4rem] text-xs font-semibold text-accent-text";
export const AG_DETAILS = "ms-auto min-block-0 px-2 py-0 text-xs";
/** Where it comes from: Papote's (the plugin's colour), or its file's path (muted, monospaced). */
export const AG_SRC = "font-semibold text-plug [overflow-wrap:anywhere]";
export const AG_SRC_PATH = "ag-fold inline-flex flex-wrap items-center gap-[0.3rem] font-mono text-muted [overflow-wrap:anywhere]";
/** Show me, after the path: a link-looking low button. */
export const AG_SHOW = "min-block-0 border-0 bg-transparent p-0 font-sans text-xs text-accent-text underline underline-offset-2 hover:bg-transparent";
/** A value its file leaves out: inherited. */
export const AG_INH = "text-muted italic";
/** The ignored-things toggle beside the name, and the list it opens. */
export const AG_WARN = cx(
  "min-block-0 rounded-sm border border-pending-border bg-pending-bg px-2 py-0 text-xs font-semibold leading-[1.6] text-pending-text",
  "hover:border-pending-text hover:bg-pending-bg",
);
export const AG_WARNS = "m-0 mbs-1 flex flex-col gap-[0.15rem] rounded-sm bg-pending-bg py-2 pe-3 ps-[1.6rem] text-xs text-pending-text list-disc";
export const AG_WARN_NAME = "font-mono text-xs font-semibold";
/** A file that is not loaded: why, as an error line. */
export const AG_PROBLEM = "m-0 rounded-sm border border-bad-border bg-bad-bg px-3 py-2 text-xs text-bad-text";
export const AG_PROBLEM_LEAD = "font-semibold";
/** A model the file names exactly, or a tier: as written. */
export const AG_MONO = "font-mono";
/** The note that a path was copied, or could not be. */
export const AG_NOTE = "text-xs text-muted";
/** ../look.ts's NOTICE, in the small size. */
export const AG_UNAVAIL = "m-0 rounded-sm border border-pending-border bg-pending-bg px-3 py-2 text-xs text-pending-text";
export const AG_DEF = cx(
  "ag-fold grid grid-cols-[repeat(2,minmax(0,1fr))] items-end gap-2",
  "@max-[56rem]/page:max-inline-[26rem] @max-[30rem]/page:grid-cols-[minmax(0,1fr)]",
  "[&_.ui-select]:inline-full [&_.ui-select]:min-inline-0 [&_.ui-select]:px-[0.45rem] [&_.ui-select]:py-[0.3rem] [&_.ui-select]:text-xs",
  "[&_.ui-select:disabled]:bg-surface-2",
);
export const AG_LBL = "flex min-inline-0 flex-col gap-[0.15rem] text-xs text-muted";
/** Reset: a low button at the row's end, shown while a default is set. */
export const AG_RESET = "col-span-full justify-self-end text-xs @max-[56rem]/page:justify-self-start";
export const AG_ERR = "col-span-full m-0 text-xs text-bad-text";
/** The default's warning, under the selects. */
export const AG_DEF_NOTE = cx(AG_UNAVAIL, "col-span-full");

/* ---------- General: Papote's version and updates ---------- */

export const GU_APP = "flex items-center gap-3 [&_h2]:text-md";
export const GU_LOGO = "[--logo-ground:var(--surface)]";
export const GU_STATE = "flex flex-col gap-3 border-bs border-border pbs-3";
export const GU_LINE = "flex flex-wrap items-center gap-x-2 gap-y-1 text-sm";
export const GU_LINE_MUTED = cx(GU_LINE, "text-muted");
/** The new version's dot: base.css's `dot-run`, in the accent. */
export const GU_NEW = "inline-block inline-[8px] block-[8px] flex-none rounded-[50%] bg-accent shadow-[0_0_0_3px_var(--accent-soft)]";
const MARK = "inline-grid inline-[1.2rem] block-[1.2rem] flex-none place-items-center rounded-[50%] text-[0.7rem] font-bold";
export const GU_OKMARK = cx(MARK, "bg-ok-bg text-ok-text");
export const GU_ERRMARK = cx(MARK, "bg-bad-bg text-bad-text");
/** Papote's release notes: its Markdown draws as MarkdownView's `news` look. */
export const GU_NEWS = "flex flex-col items-start gap-1 rounded-sm bg-surface-2 px-3 py-2 text-sm";
/** The line after a group of radios. */
export const GU_RADIO_NOTE = "mbs-2 text-xs text-muted";

/** A progress bar (the update's download); `PROG_IND` when its size is not known, a bar sliding along. */
const PROG_BASE = "block-[6px] max-inline-[28rem] overflow-hidden rounded-[2px] bg-surface-2 [&>i]:block [&>i]:block-full [&>i]:rounded-[2px] [&>i]:bg-accent";
export const PROG = PROG_BASE;
export const PROG_IND = cx(
  PROG_BASE,
  "[&>i]:inline-[35%] [&>i]:animate-prog motion-reduce:[&>i]:animate-none motion-reduce:[&>i]:inline-full motion-reduce:[&>i]:opacity-50",
);

/** The pre-flight dialog: its sections, the running conversations, and its wider choices. */
export const GU_PF_SEC = "flex flex-col gap-2 [&_h3]:flex [&_h3]:items-center [&_h3]:gap-2 [&_h3]:text-sm";
export const GU_RUNS = "m-0 flex list-none flex-col p-0";
export const GU_RUN = "flex items-center gap-3 border-bs border-border py-2 text-sm first:border-bs-0";
/** ../look.ts's CHOICE, its button column 13rem wide from 26rem (its CHOICES is the container). */
export const GU_CHOICE = cx(CHOICE, "@min-[26rem]/choices:grid-cols-[13rem_minmax(0,1fr)]");

/* ---------- A list setting's add field (SettingLists.tsx) ---------- */

/** The field to add one, and its button; the error drops under them. */
export const GRANT_ADD = cx(
  "flex flex-wrap items-center gap-2",
  "[&_.ui-text-field]:flex-[1_1_12rem] [&_.ui-text-field[aria-invalid=true]]:border-bad-text",
);

/* ---------- A plugin's settings page (PluginSettings.tsx) ---------- */

/** A setting whose control is wide (a list, a path): its words, then the control under them. */
export const PS_BLOCK = "flex flex-col gap-2 border-bs border-border py-3 text-sm first-of-type:border-bs-0 [&>*>b]:font-semibold";
/** A setting's control and what is said under it, at the row's end. */
export const PS_CONTROL = "flex flex-col items-end gap-1 @max-[35rem]/page:items-start [&_.ui-text-field]:inline-[16rem] [&_.ui-text-field]:max-inline-full";
/** The value of the file that does not apply, and why; Approve after it when it waits for that. */
export const PS_ISSUE = "m-0 flex flex-wrap items-center gap-2 rounded-sm border border-pending-border bg-pending-bg px-2 py-1 text-xs text-pending-text";

/* ---------- Providers & models (Providers.tsx) ---------- */

/** The list's head: the h2, then Detect and when it last ran, which drop under it on a narrow page. */
export const PV_HEAD = "flex flex-wrap items-center gap-x-3 gap-y-2 [&_h2]:me-auto";
export const PV_DETECTED = "basis-full text-xs text-muted";
/** One provider: its dot, its words, then its button; the button drops under the words when narrow. */
export const PV_LIST = "m-0 flex list-none flex-col p-0";
export const PV_ROW = cx(
  "grid grid-cols-[auto_minmax(0,1fr)_auto] items-start gap-x-3 gap-y-2 border-bs border-border py-3 first:border-bs-0",
  "@max-[35rem]/page:grid-cols-[auto_minmax(0,1fr)] @max-[35rem]/page:[&>.ui-button]:col-start-2 @max-[35rem]/page:[&>.ui-button]:justify-self-start",
);
/** The default's row: marked at its start, as Agents marks a row with a default. */
export const PV_ROW_DEFAULT = cx(PV_ROW, "-ms-4 ps-4 shadow-[inset_3px_0_0_var(--accent)] @max-regular/page:-ms-3 @max-regular/page:ps-3");
export const PV_DOT_PLACE = "mbs-[0.45rem]";
export const PV_NAME = "flex flex-wrap items-center gap-2 text-sm [&_b]:font-semibold";
/** Why a row is not configured, in a sentence of ours. */
export const PV_PROBLEM = "text-sm";
/** How it was found, in the server's words: a second line, broken anywhere so a long path wraps. */
export const PV_DETAIL = "text-xs text-muted [overflow-wrap:anywhere]";
export const PV_LINE = "text-xs text-muted [&_b]:font-semibold [&_b]:text-text";
/** The default for new conversations, and Automatic beside it. */
export const PV_CHOICE = "flex flex-wrap items-center gap-x-3 gap-y-2 rounded-sm border border-border bg-surface-2 px-3 py-2 text-sm";

/** The Settings pages' workspace picker (WorkspaceScope.tsx): its popover, as wide as the header's list. */
export const SCOPE_POP = "inline-[min(24rem,calc(100vw-1rem))]";
/** Its line while the list loads, is empty, or failed (with `text-bad-text`). */
export const SCOPE_NOTE = "flex items-center gap-1 px-2 text-xs text-muted";
export const SCOPE_NOTE_BAD = "px-2 text-xs text-bad-text";

/* ---------- Providers & models › Tiers (Tiers.tsx) ---------- */

/** One provider's tiers: its name, then a row per tier. */
export const TV_PROVIDER = "flex flex-col gap-1 border-bs border-border py-3 first:border-bs-0";
export const TV_NAME = "flex flex-wrap items-center gap-2 text-sm [&_b]:font-semibold";
/** A tier: its name, its select, then what it runs on; the note drops under on a narrow page. */
export const TV_ROW = cx(
  "grid grid-cols-[5.5rem_minmax(0,16rem)_minmax(0,1fr)] items-center gap-x-3 gap-y-1 py-1 text-sm",
  "@max-[35rem]/page:grid-cols-[minmax(0,1fr)] @max-[35rem]/page:py-2",
);
export const TV_TIER = "font-semibold";
export const TV_NOTE = "text-xs text-muted";
export const TV_NOTE_BAD = "text-xs text-pending-text";
export const TV_ERR = "col-span-full m-0 text-xs text-bad-text";

/** On a Settings › Agents row: what its file's tier resolved to (`warn`: another tier stood in, or none). */
export const AG_TIER = "ag-fold m-0 text-xs text-muted";
export const AG_TIER_WARN = "ag-fold m-0 rounded-sm border border-pending-border bg-pending-bg px-2 py-1 text-xs text-pending-text";
/** That warning in a few words beside the agent's name, which a closed row shows too. */
export const AG_TIER_MARK = "rounded-sm border border-pending-border bg-pending-bg px-[0.4rem] text-xs font-semibold text-pending-text";
export const AG_TIER_LINK = "text-accent-text underline underline-offset-2";

/* ---------- A plugin's process state (ProcessLine, IdleStop's list) ---------- */

export const PROC_STATE = "inline-flex flex-wrap items-center gap-[0.4rem] text-xs text-muted [&_b]:font-semibold [&_b]:text-text data-[state=failed]:[&_b]:text-bad-text";
export const PROC_DOT_IDLE = "inline-block inline-[8px] block-[8px] flex-none rounded-[50%] border-[1.5px] border-muted";
export const PROC_DOT_FAIL = "inline-block inline-[8px] block-[8px] flex-none rounded-[50%] bg-bad-text";
export const PROC_DOT_OFF = "inline-block inline-[8px] block-[8px] flex-none rounded-[50%] bg-border-strong";
export const PROC_LIST = "m-0 flex list-none flex-col p-0";
export const PROC_ROW = cx(
  "grid grid-cols-[minmax(7rem,9rem)_minmax(0,1fr)_auto] items-center gap-x-3 gap-y-1 border-bs border-border py-2 text-sm first:border-bs-0 [&>b]:font-semibold",
  "@max-[35rem]/page:grid-cols-[minmax(0,1fr)_auto] @max-[35rem]/page:[&>.sx-pstate]:col-span-full @max-[35rem]/page:[&>.sx-pstate]:row-start-2",
);
