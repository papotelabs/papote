// A plugin's store page's look (mockup: marketplace-plugin.html's own <style>), as Tailwind class
// lists (src/styles/tailwind.css): the back link and breadcrumb, the header, then About,
// Dependencies, What it adds, Permissions and the Details column, and the Markdown they show.
// Each list is written whole, for Tailwind to find it here. Narrow layouts follow the page's width
// (container `page`), as the mockup's do: `@max-regular/page:` is the compact page; 64rem, 56rem
// and 30rem are the mockup's, where its columns stop fitting.

import { cx } from "../lib/native";
import { CARD } from "./look";

/* ---------- The page: back link and breadcrumb ---------- */

export const MP_NAV = "flex flex-wrap items-center gap-x-3 gap-y-1 text-sm [&>.tool-link]:font-semibold [&>.tool-link]:no-underline";
export const MP_CRUMBS = "m-0 flex list-none flex-wrap items-center gap-[0.3rem] p-0 text-xs text-muted";
/** The back link's arrow: it points the other way right to left. */
export const MP_BACK_ICON = "me-[0.15rem] align-[-0.15em] rtl:-scale-x-100";
/** A crumb after the first: a › before it (a ‹ right to left). */
export const MP_CRUMB_NEXT = "before:me-[0.3rem] before:content-['›'] rtl:before:content-['‹']";
export const MP_CRUMB_LINK = "text-inherit";
export const MP_CRUMB_HERE = "font-semibold text-text [overflow-wrap:anywhere]";
/** "Everything on this page comes from its plugin.json." */
export const MP_LEGEND = "m-0 flex items-center gap-[0.35rem] text-xs text-muted";
export const MP_LEGEND_FILE = "font-mono text-xs text-text";

/* ---------- The header: logo, name and facts, the action; the action under the name on a compact page ---------- */

export const MP_HERO = cx(
  "grid grid-cols-[auto_minmax(0,1fr)_auto] items-start gap-x-4 gap-y-3 rounded-md border border-border bg-surface p-4",
  "@max-regular/page:grid-cols-[auto_minmax(0,1fr)] @max-regular/page:gap-3 @max-regular/page:p-3",
);
export const MP_ID = "flex min-inline-0 flex-col gap-[0.35rem]";
export const MP_NAME = "text-xl leading-[1.15] tracking-[-0.01em] [overflow-wrap:anywhere] @max-regular/page:text-lg";
export const MP_BY = "text-sm text-muted";
export const MP_FACTS = "flex flex-wrap items-center gap-x-2 gap-y-[0.35rem] text-xs text-muted";
export const MP_SEP = "text-border-strong";
export const MP_SHORT = "col-[2/-1] m-0 max-inline-[40rem] text-sm text-muted @max-regular/page:col-[1/-1]";
/** Open, Add or Remove, Update, and the state line: stacked at the end; full width on a compact page. */
export const MP_ACT = cx(
  "flex flex-col items-end gap-2 [&>.ui-button]:whitespace-nowrap [&>.ui-button:disabled]:opacity-55",
  "@max-regular/page:col-[1/-1] @max-regular/page:row-[2] @max-regular/page:items-stretch",
  "@max-regular/page:[&>.ui-button]:justify-center @max-regular/page:[&>.ui-button]:min-block-[44px]",
);
export const MP_BLOCKED = "max-inline-[22rem] text-end @max-regular/page:max-inline-none @max-regular/page:text-start";
export const MP_STATELINE = cx(
  "inline-flex flex-wrap items-center justify-end gap-[0.35rem] text-end text-xs text-muted",
  "@max-regular/page:justify-start @max-regular/page:text-start",
);
/** "would be added": a requirement Add brings in, dashed in the review colour. */
export const BADGE_PROP = "inline-block rounded-pill border border-dashed border-review bg-pending-bg px-[0.45rem] py-[0.05rem] text-xs font-semibold whitespace-nowrap text-pending-text";

/* ---------- Two columns: the plugin's parts, then its details; one on a narrow page ---------- */

export const MP_COLS = cx(
  "grid grid-cols-[minmax(0,1fr)_17rem] items-start gap-4",
  "@max-[64rem]/page:grid-cols-[minmax(0,1fr)_15rem] @max-[56rem]/page:grid-cols-[minmax(0,1fr)]",
);
export const MP_MAIN = "flex min-inline-0 flex-col gap-4";
export const MP_SIDE = "sticky inset-bs-3 flex min-inline-0 flex-col gap-4 @max-[56rem]/page:static";
/** A part: Settings' card, its h2 with a muted note on the baseline. */
export const MP_SEC = cx(CARD, "[&_h2]:flex [&_h2]:flex-wrap [&_h2]:items-baseline [&_h2]:gap-2");
/** The muted words after a heading ("checked against…"). */
export const MP_H_NOTE = "text-xs font-normal text-muted";
export const MP_NONE = "m-0 text-sm text-muted";

/* ---------- About: screenshots and keywords ---------- */

export const MP_SHOTS = cx(
  "m-0 grid list-none auto-cols-[minmax(13rem,1fr)] grid-flow-col gap-3 overflow-x-auto p-0 pbe-[4px] snap-x snap-mandatory",
  "@max-regular/page:auto-cols-[78%]",
);
export const MP_SHOT = "min-inline-0 snap-start";
export const MP_FIGURE = "m-0 flex flex-col gap-1";
export const MP_CAPTION = "text-xs text-muted";
const SHOT_FRAME = "inline-full aspect-[16/10] rounded-sm border border-border-strong bg-surface-2 shadow-[0_1px_2px_rgb(0_0_0/0.06)]";
export const MP_SHOT_IMG = cx(SHOT_FRAME, "block object-cover object-left-top");
export const MP_SHOT_PH = cx(SHOT_FRAME, "grid place-items-center border-dashed text-xs text-muted");

export const MP_KW = "flex flex-wrap items-center gap-1";
export const MP_KW_LABEL = "me-1 flex flex-col gap-[0.2rem] text-xs font-semibold text-muted";
export const MP_KW_LIST = "m-0 flex list-none flex-wrap gap-1 p-0";
const KW_CHIP = "inline-flex items-center gap-1 rounded-pill border border-border bg-surface px-[0.6rem] py-[0.2rem] text-xs whitespace-nowrap text-muted";
/** A keyword: a link to the Marketplace's search for it; touch-sized on a compact page. */
export const MP_KW_LINK = cx(KW_CHIP, "no-underline hover:border-accent hover:text-accent-text @max-regular/page:min-block-[44px]");
/** A keyword with nothing left to search for. */
export const MP_KW_TEXT = KW_CHIP;

/* ---------- Dependencies ---------- */

export const MP_DEPS = "flex flex-col";
export const MP_DGROUP = cx(
  "grid grid-cols-[9.5rem_minmax(0,1fr)] items-start gap-x-3 gap-y-2 border-bs border-border py-3 first:border-bs-0 first:pbs-0",
  "@max-regular/page:grid-cols-[minmax(0,1fr)] @max-regular/page:gap-2",
);
export const MP_DGROUP_H = cx(
  "flex flex-col gap-[0.1rem] pbs-[0.35rem]",
  "@max-regular/page:flex-row @max-regular/page:flex-wrap @max-regular/page:items-baseline @max-regular/page:gap-[0.4rem] @max-regular/page:pbs-0",
);
export const MP_DLIST = "m-0 flex list-none flex-col gap-2 p-0";
const DEP = "grid items-center gap-x-2 gap-y-1 rounded-sm border px-3 py-2 text-sm";
/** A plugin it requires, a plugin that requires it, a slot's order. */
export const MP_DEP = cx(DEP, "grid-cols-[minmax(0,1fr)_auto] border-border bg-surface");
/** A requirement Add would bring in: dashed, in the pending tint. */
export const MP_DEP_ADDS = cx(DEP, "grid-cols-[minmax(0,1fr)_auto] border-dashed border-review bg-pending-bg");
/** A program it needs, its icon first; the badge under the name on a very narrow page. */
export const MP_DEP_ICON = cx(
  DEP,
  "grid-cols-[auto_minmax(0,1fr)_auto] border-border bg-surface",
  "@max-[30rem]/page:grid-cols-[auto_minmax(0,1fr)]",
);
/** A row's name line: the name, its id and its version range on the baseline. */
export const MP_DEP_NAME = "inline-flex flex-wrap items-baseline gap-[0.4rem]";
/** Its meta line where Add would bring it in. */
export const MP_DEP_NOTE_ADDS = "text-xs text-pending-text";
/** What ends a row (a badge, View): under the name, at its start, on a very narrow page. */
export const MP_DEP_END = "@max-[30rem]/page:justify-self-start";
/** The same after an icon: in the name's column. */
export const MP_DEP_END_ICON = "@max-[30rem]/page:col-start-2 @max-[30rem]/page:justify-self-start";
export const MP_DEP_PLUG = "inline-grid inline-[1.7rem] block-[1.7rem] flex-none place-items-center rounded-[0.45rem] border border-border bg-surface text-[0.9rem]";
/** A plugin id in a dependency's name line. */
export const MP_DEP_ID = "font-mono text-xs";
export const MP_VER = "rounded-[4px] border border-border bg-surface-2 px-[0.35rem] font-mono text-xs font-medium";
export const MP_BAD = "text-bad-text";

/* ---------- What it adds ---------- */

export const MP_ADDS = "m-0 grid list-none grid-cols-[repeat(auto-fill,minmax(15rem,1fr))] gap-2 p-0";
const ADD = "grid grid-cols-[1.8rem_minmax(0,1fr)] items-start gap-2 rounded-sm border border-border bg-surface px-3 py-2 text-sm";
export const MP_ADD = ADD;
export const MP_ADD_WIDE = cx(ADD, "col-[1/-1]");
/** Its title, a little lighter than bold. */
export const MP_ADD_NAME = "font-semibold";
export const MP_ADD_K = "inline-grid inline-[1.8rem] block-[1.8rem] place-items-center rounded-[0.45rem] bg-alt-bg text-[0.95rem] text-alt-text";
export const MP_SLOT = "font-mono text-xs text-muted";
/** Its tools' names, or a permission's values: small code pills. */
export const MP_VALS = "mbs-[0.2rem] flex flex-wrap gap-[0.3rem]";
const VAL = "rounded-[4px] border bg-surface-2 px-[0.35rem] font-mono text-xs [overflow-wrap:anywhere]";
export const MP_VAL = cx(VAL, "border-border");
/** A file root it cannot start with here. */
export const MP_VAL_UNUSABLE = cx(VAL, "border-bad-border");

/* ---------- Permissions ---------- */

export const MP_PERM_LEAD = "m-0 flex items-center gap-[0.35rem] text-xs text-muted";
export const MP_PERMS = "m-0 flex list-none flex-col gap-2 p-0";
export const MP_PERM = "grid grid-cols-[1.6rem_minmax(0,1fr)] items-start gap-2 rounded-sm border border-border bg-surface px-3 py-2 text-sm";
/** Its icon, larger than the text: `!` over Glyph's 1em. */
export const MP_PERM_ICON = "mx-auto mbs-[0.15rem] inline-[1.15rem]! block-[1.15rem]! text-muted";

/* ---------- Details ---------- */

export const MP_DL = "m-0 flex flex-col text-sm";
export const MP_DL_ROW = "flex flex-col gap-[0.15rem] border-bs border-border py-2 first:border-bs-0 first:pbs-0";
export const MP_DT = "text-xs text-muted";
const DD = "m-0 flex min-inline-0 flex-wrap items-center gap-x-2 gap-y-[0.3rem] [overflow-wrap:anywhere]";
export const MP_DD = DD;
export const MP_DD_MONO = cx(DD, "font-mono text-xs");
export const MP_LINKS = "m-0 flex min-inline-0 flex-col flex-wrap items-start gap-x-2 gap-y-[0.3rem] [overflow-wrap:anywhere]";
export const MP_LINK = "inline-flex items-center gap-[0.35rem] text-start";
export const MP_CATNOTE = "m-0 text-xs text-muted";
export const MP_WARN = cx(
  "flex flex-col gap-2 rounded-sm border border-pending-border bg-pending-bg px-3 py-2 text-sm text-pending-text",
  "[&_h2]:flex [&_h2]:items-center [&_h2]:gap-[0.35rem] [&_h2]:text-sm [&_p]:m-0",
  "[&_ul]:m-0 [&_ul]:list-disc [&_ul]:ps-[1.1rem] [&_ul]:text-xs [&_ul]:[overflow-wrap:anywhere]",
);

/* ---------- Markdown (About, the release notes, Papote's own news) ---------- */

/** By where it shows: a store page's About, its Details' release notes, Papote's update news. */
export const MD_ROOT = {
  about: "flex max-inline-[46rem] flex-col gap-2 text-sm leading-[1.6] [overflow-wrap:anywhere]",
  notes: "flex max-inline-[46rem] flex-col gap-2 text-xs leading-[1.5] [overflow-wrap:anywhere]",
  news: "flex max-inline-[46rem] flex-col gap-2 text-sm leading-[1.6] [overflow-wrap:anywhere]",
} as const;
export type MarkdownLook = keyof typeof MD_ROOT;
/** A list, its bullets or numbers; Papote's news indents a little less. */
export const MD_LIST = {
  about: "m-0 flex flex-col gap-[0.15rem] ps-[1.2rem] [ol&]:list-decimal [ul&]:list-disc",
  notes: "m-0 flex flex-col gap-[0.15rem] ps-[1.2rem] [ol&]:list-decimal [ul&]:list-disc",
  news: "m-0 flex flex-col gap-[0.15rem] ps-[1.1rem] [ol&]:list-decimal [ul&]:list-disc",
} as const;
/** A paragraph: inline inside a list item, so the item's marker sits on its first line. */
export const MD_P = "m-0 [li>&]:inline";
/** A heading: the card's size in a store page (its [&_h3]), a little larger in Papote's news. */
export const MD_H3 = "m-0 text-[1.17em]";
export const MD_H4 = "m-0 text-sm";
export const MD_QUOTE = "m-0 flex flex-col gap-2 border-s-[3px] border-border-strong ps-3 text-muted";
export const MD_CODE = "rounded-[4px] border border-border bg-surface-2 px-[0.25rem] py-0 font-mono text-[0.85em]";
export const MD_PRE = "m-0 overflow-x-auto rounded-sm border border-border bg-surface-2 p-2 font-mono text-xs whitespace-pre";
/** The code inside a block: the block draws the frame. */
export const MD_PRE_CODE = "font-mono text-[0.85em]";
export const MD_HR = "mx-auto my-[0.5em] inline-full border-0 border-bs border-border";
export const MD_IMG = "block block-auto max-inline-[min(100%,32rem)] rounded-sm border border-border";
export const MD_IMG_MISSING = "inline-block rounded-sm border border-dashed border-border-strong px-[0.35rem] py-0 text-xs text-muted";

/* ---------- Programs: detected path, version, state ---------- */

export const MP_PROGS = "m-0 flex list-none flex-col gap-2 p-0";
export const MP_PROG = cx(
  "grid grid-cols-[1.6rem_minmax(0,1fr)_auto] items-start gap-x-3 gap-y-1 rounded-sm border border-border bg-surface px-3 py-2 text-sm",
  "[&>.ui-glyph]:mx-auto [&>.ui-glyph]:mbs-[0.15rem] [&>.ui-glyph]:text-muted",
  "data-[tone=bad]:border-bad-border data-[tone=bad]:bg-bad-bg data-[tone=warn]:border-pending-border data-[tone=warn]:bg-pending-bg",
);
export const MP_PROG_PATH = "font-mono text-[0.72rem] [overflow-wrap:anywhere]";
export const MP_DETECT = "flex flex-wrap items-center gap-x-3 gap-y-2 text-xs text-muted";

/* ---------- Usage ---------- */

export const MP_TILES = "grid grid-cols-[repeat(auto-fill,minmax(9rem,1fr))] gap-2";
export const MP_TILE = cx(
  "flex min-inline-0 flex-col gap-[0.15rem] rounded-sm border border-border bg-surface px-3 py-2",
  "data-[tone=bad]:border-bad-border data-[tone=bad]:[&>.sx-v]:text-bad-text",
);
export const MP_TILE_K = "flex items-center gap-[0.35rem] text-xs text-muted";
export const MP_TILE_V = "sx-v text-lg leading-[1.2] font-bold tabular-nums";
export const MP_TILE_B = "text-xs text-muted tabular-nums";
export const MP_USE_HEAD = "flex flex-wrap items-center gap-x-3 gap-y-2 [&_h2]:me-auto";
export const MP_USE_FOOT = "flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted";
