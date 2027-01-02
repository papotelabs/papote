// The look of Markdown (MarkdownTree.tsx), as Tailwind class lists: a document a view shows
// (`ui-markdown`, DOC_LOOK) and the parts a store page's Markdown shares with it (tables, task
// items, placeholders), and the parts only a document has (an aligned `<div>`, `<kbd>`, `<details>`,
// a GitHub alert). Every class is written whole.

import type { Tone } from "@papote/plugin";
import type { MdAlertKind } from "../../state/markdownNodes";
import type { MdLook } from "./MarkdownTree";
import { TEXT_LINK } from "./linkLook";

/**
 * `ui-markdown` itself: the box that scrolls. In a plugin tab it takes the room left and scrolls
 * alone (the `fills` variant, viewLook.ts's TAB_PAGE); elsewhere it is as tall as its text.
 * `relative` keeps the links' screen-reader text (`sr-only`, absolute) inside it: else it
 * stretches the page below the box and the window scrolls too.
 */
export const DOC_ROOT = "ui-markdown relative block min-block-0 min-inline-0 overflow-auto";
/** The text: as wide as its pane, as the rest of a tab's page (no cap: it left a wide empty margin). */
export const DOC_BODY = "flex flex-col gap-3 pe-2 pbe-4 text-md leading-[1.6] [overflow-wrap:anywhere]";
/** Said under a document cut at its size cap. */
export const DOC_CUT = "m-0 border-bs border-border pbs-2 text-sm text-muted italic";

/**
 * Shared with a store page's Markdown: a table scrolls sideways in its own box (MD_TABLE_WRAP).
 * The box around it (MD_TABLE_BOX) says which ends hide more of it (`data-more-start`,
 * `data-more-end`: ui/lib/scrollEdges.ts) and shades them (MD_TABLE_SHADE), over the cells.
 */
export const MD_TABLE_BOX = "group/table relative min-inline-0 max-inline-full";
export const MD_TABLE_WRAP = "max-inline-full overflow-x-auto";
export const MD_TABLE_SHADE = {
  start:
    "pointer-events-none absolute inset-y-0 start-0 inline-4 bg-linear-to-r from-border-strong/70 to-transparent opacity-0 transition-opacity duration-150 group-data-[more-start]/table:opacity-100 motion-reduce:transition-none rtl:-scale-x-100",
  end:
    "pointer-events-none absolute inset-y-0 end-0 inline-4 bg-linear-to-l from-border-strong/70 to-transparent opacity-0 transition-opacity duration-150 group-data-[more-end]/table:opacity-100 motion-reduce:transition-none rtl:-scale-x-100",
} as const;
export const MD_TABLE = "border-collapse text-sm leading-[1.5]";
/** Cells wrap at words only: a narrow window scrolls the table sideways rather than split a word (state/markdownTable.ts: how narrow a column gets). */
export const MD_TH = "border border-border bg-surface-2 px-2 py-1 align-bottom font-semibold [overflow-wrap:normal]";
export const MD_TD = "border border-border px-2 py-1 align-top [overflow-wrap:normal]";
/**
 * A task item: no bullet. Its box stands in the list's gutter where a sibling's bullet is (about
 * half an em and 8px before the text), on the text's first line: the text, which follows the box,
 * takes none of the list's space between an item's blocks (`li&` outweighs that rule); its own blocks do.
 */
export const MD_TASK = "relative list-none [&>span]:absolute [&>span]:start-[calc(-1em_-_0.5rem)] [&>span]:text-muted [li&>div]:mbs-0 [&>div>*+*]:mbs-1";
export const MD_PICTURE =
  "inline-flex items-center gap-1 rounded-sm border border-dashed border-border-strong px-[0.35rem] py-0 text-[0.85em] text-muted";
/** An image shown (MarkdownImages.tsx): never wider than its line, its proportions kept. */
export const MD_IMAGE = "inline-block block-auto max-inline-full rounded-sm align-middle";
/** A web image's placeholder, which loads it: MD_PICTURE's box as a button, in the text's own font. */
export const MD_PICTURE_LOAD = "cursor-pointer bg-transparent font-[inherit] hover:border-accent hover:text-text";
/** The host in it, after the alt text. */
export const MD_PICTURE_HOST = "border-s border-border-strong ps-1 font-mono text-[0.9em]";
/** A link among the document's words: linkLook.ts's. */
export const MD_LINK = TEXT_LINK;

/** A document's `<div align>`: its blocks, spaced as the document's own; the alignment is the tree's (`text-center`). */
export const MD_DIV = "flex min-inline-0 flex-col gap-3";
/** A document's `<kbd>`: a key cap. */
export const MD_KBD = "rounded-[4px] border border-be-2 border-border-strong bg-surface-2 px-[0.3rem] py-0 font-mono text-[0.85em]";
/** A document's `<details>`: a box whose first line unfolds the rest. */
export const MD_DETAILS = {
  box: "m-0 min-inline-0 rounded-sm border border-border px-3 py-2",
  summary: "cursor-pointer font-semibold",
  body: "mbs-2 flex min-inline-0 flex-col gap-3",
} as const;

/** A GitHub alert (`> [!NOTE]`): a quote with a rule in its tone's colour, its labelled mark first, the text in the document's own colour. */
export const MD_ALERT = {
  box: "m-0 flex min-inline-0 flex-col gap-2 border-s-[3px] py-1 ps-3",
  label: "m-0 flex items-center gap-1 text-sm font-semibold",
} as const;
/** Each kind's tone and mark, GitHub's order: Note, Tip, Important, Warning, Caution. */
export const MD_ALERT_KIND: Record<MdAlertKind, { tone: Tone; icon: string }> = {
  note: { tone: "primary", icon: "info" },
  tip: { tone: "success", icon: "lightbulb" },
  important: { tone: "primary", icon: "circle-alert" },
  warning: { tone: "warning", icon: "triangle-alert" },
  caution: { tone: "danger", icon: "shield-alert" },
};
/** A tone's rule and label colours, the callout's own (feedback/feedbackLook.ts). */
export const MD_ALERT_TONE: Record<Tone, { box: string; label: string }> = {
  neutral: { box: "border-border-strong", label: "text-muted" },
  primary: { box: "border-accent-text", label: "text-accent-text" },
  success: { box: "border-ok-text", label: "text-ok-text" },
  warning: { box: "border-pending-text", label: "text-pending-text" },
  danger: { box: "border-bad-text", label: "text-bad-text" },
};

export const DOC_LOOK: MdLook = {
  p: "m-0",
  heading: {
    1: "m-0 border-be border-border pbe-1 text-xl font-semibold leading-[1.25] [&:not(:first-child)]:mbs-2",
    2: "m-0 border-be border-border pbe-1 text-lg font-semibold leading-[1.3] [&:not(:first-child)]:mbs-2",
    3: "m-0 text-[1.0625rem] font-semibold leading-[1.4] [&:not(:first-child)]:mbs-1",
    4: "m-0 text-md font-semibold",
    5: "m-0 text-sm font-semibold",
    6: "m-0 text-sm font-semibold text-muted",
  },
  pre: "m-0 overflow-x-auto rounded-sm border border-border bg-surface-2 p-3 font-mono text-sm leading-[1.5] whitespace-pre",
  preCode: "font-mono",
  quote: "m-0 flex flex-col gap-2 border-s-[3px] border-border-strong ps-3 text-muted",
  list: "m-0 flex flex-col gap-1 ps-6 [ol&]:list-decimal [ul&]:list-disc [ul_&]:[ul&]:list-[circle] [&>li>*+*]:mbs-1",
  task: MD_TASK,
  code: "rounded-[4px] border border-border bg-surface-2 px-[0.25rem] py-0 font-mono text-[0.85em]",
  link: MD_LINK,
  hr: "m-0 border-0 border-bs border-border",
  tableWrap: MD_TABLE_WRAP,
  table: MD_TABLE,
  th: MD_TH,
  td: MD_TD,
  picture: MD_PICTURE,
};

/** A wiki link as its source text, for when nothing draws it: `[[page]]`, or `[[page|label]]`. */
export function wikiSource(href: string, label: string | null): string {
  const named = label === null ? "" : `|${label}`;
  return `[[${href}${named}]]`;
}
