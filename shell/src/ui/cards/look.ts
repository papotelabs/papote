// The core cards' look, as core-cards.html draws them (wiki: Core tools and cards), as Tailwind
// class lists (src/styles/tailwind.css). Each list is written whole, for Tailwind to find it here.

import { cx } from "../lib/native";

/**
 * Every card's wrapper (CardView): its parts in a column, and a button that cannot be pressed yet
 * (turn-failed's Try again during its countdown) greyed, the primary one keeping its fill.
 */
export const CARD_FRAME = cx(
  "flex flex-col gap-2 [scroll-margin-block-start:var(--space-4)]",
  "[&_.ui-button:disabled]:cursor-not-allowed [&_.ui-button:disabled]:border-border-strong [&_.ui-button:disabled]:bg-surface-2",
  "[&_.ui-button:disabled]:text-muted [&_.ui-button:disabled]:opacity-45",
  "[&_.ui-button[data-tone=primary]:disabled]:border-accent [&_.ui-button[data-tone=primary]:disabled]:bg-accent",
  "[&_.ui-button[data-tone=primary]:disabled]:text-on-accent",
);

/** A card waiting for an answer: the pending tone. */
export const REQ = "m-0 flex flex-col gap-2 rounded-md border border-pending-border bg-pending-bg p-3 text-sm";

/** A card that failed or was refused: the bad tone. */
export const REQ_BAD = "m-0 flex flex-col gap-2 rounded-md border border-bad-border bg-bad-bg p-3 text-sm";

/**
 * Every card's head (parts.tsx CardHead): its icon, its title, then its badge with Explain's "?" as
 * one unit at the row's end. The title takes the room left and wraps inside it; only when the row
 * cannot hold a title of 10rem beside them does the unit drop under the title, whole.
 */
export const CARD_HEAD = "flex flex-wrap items-center gap-x-2 gap-y-1";
/** The head as a bar over the card's body (the file, secret and plugin cards). */
export const CARD_HEAD_BAR = "border-be border-border bg-bg px-3 py-2";
/** The title: semibold on a plain head, its `<b>` alone on a bar (a caption stays plain). */
export const CARD_HEAD_TITLE = "min-inline-0 flex-[1_1_10rem] [overflow-wrap:anywhere]";
export const CARD_HEAD_TITLE_WEIGHT = { plain: "font-semibold", bar: "[&_b]:font-semibold" } as const;
/** The badge and the "?": never apart, never shrunk. */
export const CARD_HEAD_END = "ms-auto inline-flex flex-none items-center gap-2";

/** The card's buttons. */
export const ACTIONS = "flex flex-wrap gap-2";

/** A line of text on a card. */
export const LINE = "text-xs";

/** A line of text on a card, in the muted tone. */
export const LINE_MUTED = "text-xs text-muted";

/** What a card collapses to once settled, by tone. */
const SETTLED = "flex inline-fit max-inline-full flex-wrap items-center gap-2 rounded-md border px-[0.65rem] py-[0.3rem] text-xs [&_b]:font-semibold [&_b]:text-text";
export const SETTLED_TONE = {
  ok: cx(SETTLED, "border-ok-border bg-ok-bg text-ok-text"),
  no: cx(SETTLED, "border-border-strong bg-surface-2 text-muted"),
  bad: cx(SETTLED, "border-bad-border bg-bad-bg text-bad-text"),
} as const;

/** The "Settled" word before the line. */
export const SETTLED_WHEN = "text-xs font-semibold text-muted";

/** A provider's message, as the code block of the conversation draws one, wrapped. */
export const CODE_BLOCK =
  "overflow-auto rounded-sm bg-code-bg px-3 py-2 font-mono text-[0.7rem] leading-[1.55] whitespace-pre-wrap text-code-text [overflow-wrap:anywhere]";

/* ---------- confirmation, notification, secret (permission-cards-options.html's .pd, core-cards.html's .kline, .ksecret) ---------- */

/**
 * The confirmation card, one plain card whoever asks, its emphasis earned by its tone
 * (permission-cards-options.html's D, "tone ladder"): quiet keeps the plain border, notable a
 * stronger one, careful the pending edge and a 3px bar.
 */
const CONFIRM = "m-0 flex min-inline-0 flex-col gap-2 rounded-md border bg-surface p-3 text-sm";
export const CONFIRM_TONE = {
  quiet: cx(CONFIRM, "border-border"),
  notable: cx(CONFIRM, "border-border-strong"),
  careful: cx(CONFIRM, "border-pending-border shadow-[inset_3px_0_0_var(--pending-border)]"),
} as const;
/**
 * The card's title: what will be done. Isolated, so a bidi character in it cannot reorder the text
 * around it; a long path without spaces wraps anywhere rather than running past a narrow dock.
 */
export const CONFIRM_TITLE = "font-semibold leading-[1.4] [overflow-wrap:anywhere] [unicode-bidi:isolate]";
/** The risk in a plain sentence with a small icon: plain on a notable card, in a pending box on a careful one. */
const CONFIRM_NOTE = "flex items-start gap-[0.4rem] text-xs leading-[1.45] [&_.ui-glyph]:mbs-[0.15rem] [&_.ui-glyph]:flex-none";
export const CONFIRM_NOTE_TONE = {
  notable: cx(CONFIRM_NOTE, "text-text"),
  careful: cx(CONFIRM_NOTE, "rounded-sm bg-pending-bg px-[0.5rem] py-[0.35rem] text-pending-text"),
} as const;
/** "Why Papote asks you · details", folded at the card's foot. */
export const CONFIRM_MORE = "group/more";
export const CONFIRM_MORE_SUMMARY = cx(
  "inline-flex cursor-pointer list-none items-center gap-[0.3rem] text-xs text-muted select-none hover:text-text",
  "[&::-webkit-details-marker]:hidden before:inline-block before:text-[0.7em] before:content-['▸']",
  "before:transition-transform before:duration-150 group-open/more:before:rotate-90 rtl:before:content-['◂'] rtl:group-open/more:before:-rotate-90 motion-reduce:before:transition-none",
);
export const CONFIRM_MORE_BODY = "mbs-2 flex flex-col gap-2 text-xs text-muted [&_p]:m-0";
/** The confirmation's details (Markdown), in a card. */
/** The details: isolated as the title is, and each code span (an argument) in it from its neighbours. */
export const CONFIRM_DETAILS = "text-xs [unicode-bidi:isolate] [&_code]:[unicode-bidi:isolate] [&_pre]:max-block-[12rem] [&_pre]:overflow-auto";
/** Decline's reason field and its button. */
export const REASON_FORM = cx(
  "flex flex-wrap items-center gap-2 [&_.ui-text-field]:flex-[1_1_12rem] [&_.ui-text-field]:px-[0.5rem] [&_.ui-text-field]:py-[0.3rem]",
  "[&_.ui-text-field]:text-xs",
);
/** A plugin's card (`source: "plugin"`): who asks, above the title, so it never reads as Papote's own. */
export const CONFIRM_PLUGIN_HEAD = "m-0 flex flex-wrap items-center gap-x-2 gap-y-[0.15rem] text-xs [&>b]:text-text [&>b]:[unicode-bidi:isolate]";
/** What the plugin's action acts on: prominent, monospace, isolated, wrapping anywhere. */
export const CONFIRM_TARGET = cx(
  "m-0 flex flex-wrap items-baseline gap-2 rounded-sm border border-border-strong bg-surface-2 px-[0.5rem] py-[0.35rem]",
  "[&>code]:font-mono [&>code]:text-sm [&>code]:font-semibold [&>code]:text-text [&>code]:[overflow-wrap:anywhere] [&>code]:[unicode-bidi:isolate]",
);
/** The plugin's warnings: one line each, in the careful note's pending box. */
export const CONFIRM_WARNINGS = cx(
  "m-0 flex list-none flex-col gap-[0.25rem] rounded-sm bg-pending-bg px-[0.5rem] py-[0.35rem] text-xs leading-[1.45] text-pending-text",
  "[&_li]:flex [&_li]:items-start [&_li]:gap-[0.4rem] [&_li>span]:[overflow-wrap:anywhere] [&_li>span]:[unicode-bidi:isolate] [&_.ui-glyph]:mbs-[0.15rem] [&_.ui-glyph]:flex-none",
);
/**
 * A permission card's facts (GrantFacts.tsx): the item in words with the raw item in mono and its
 * size's badge on one line, then the asker's reason, quoted, under a rule at its start.
 */
export const GRANT_FACTS = "m-0 flex flex-col gap-[0.35rem]";
export const GRANT_ITEM = cx(
  "m-0 flex flex-wrap items-center gap-x-2 gap-y-[0.15rem] rounded-sm border border-border-strong bg-surface-2 px-[0.5rem] py-[0.35rem]",
  "[&>code]:font-mono [&>code]:text-xs [&>code]:text-muted [&>code]:[overflow-wrap:anywhere] [&>code]:[unicode-bidi:isolate]",
);
export const GRANT_SAYS = "font-semibold text-text [overflow-wrap:anywhere] [unicode-bidi:isolate] [&_code]:font-mono [&_code]:text-[0.9em]";
export const GRANT_REASON = cx(
  "m-0 border-s-2 border-border-strong ps-[0.6rem] text-xs leading-[1.45] [overflow-wrap:anywhere]",
  "[&>span+span]:text-text [&>span+span]:[unicode-bidi:isolate]",
);
/** Type-to-confirm: its label (the text to type in mono) over the field. */
export const TYPE_CONFIRM = cx(
  "flex flex-col gap-[0.25rem] text-xs [&_b]:font-mono [&_b]:text-text [&_b]:[unicode-bidi:isolate] [&_b]:[overflow-wrap:anywhere]",
  "[&_.ui-text-field]:px-[0.5rem] [&_.ui-text-field]:py-[0.3rem] [&_.ui-text-field]:font-mono [&_.ui-text-field]:text-xs",
);

/**
 * The notification card: one small line. Its parts may shrink and wrap, a long word anywhere, so a
 * long body stays inside the card.
 */
export const KLINE = cx(
  "flex flex-wrap items-center gap-2 rounded-md border border-border bg-surface px-[0.6rem] py-[0.35rem] text-xs",
  "[&>*]:min-inline-0 [&>*]:[overflow-wrap:anywhere] [&>.ui-glyph]:text-accent-text",
);
export const KLINE_TITLE = "text-sm font-semibold";

/** The secret card: a head, a body, a foot. */
export const XCARD = "flex flex-col overflow-hidden rounded-md border border-border bg-surface text-sm";
export const XCARD_BODY = "flex flex-col gap-2 px-3 py-2";
export const XCARD_FOOT = "flex flex-wrap items-center gap-2 border-bs border-border px-3 py-2";
/** The value's place: dots stand for it; the value is never drawn. */
export const KSECRET =
  "flex items-center gap-2 rounded-sm border border-dashed border-border-strong bg-bg px-[0.55rem] py-[0.3rem] font-mono text-[0.75rem] leading-[1.5] text-muted";
