// The secret store's and the plugin host's looks (mockup generic/styles.css, the `sx-` rules:
// Settings › Secrets, the unlock prompt, a secret setting, the locked line, the process states,
// the programs and the usage tiles), as Tailwind class lists written whole.

import { cx } from "../lib/native";

/* ---------- Settings › Secrets ---------- */

/** The store's state: a ring with its icon, what holds, then its action. */
export const SX_STATE = cx(
  "flex flex-wrap items-center gap-x-3 gap-y-2 rounded-md border border-border bg-surface-2 p-3 text-sm [&>div>b]:font-semibold",
  "data-[tone=lock]:border-pending-border data-[tone=lock]:bg-pending-bg data-[tone=lock]:[&>div>b]:text-pending-text",
  "data-[tone=bad]:border-bad-border data-[tone=bad]:bg-bad-bg data-[tone=bad]:[&>div>b]:text-bad-text",
);
export const SX_RING = cx(
  "inline-grid inline-[2.2rem] block-[2.2rem] flex-none place-items-center rounded-[50%] bg-ok-bg text-ok-text [&_.ui-glyph]:inline-[1.1rem]! [&_.ui-glyph]:block-[1.1rem]!",
  "in-data-[tone=lock]:bg-surface in-data-[tone=lock]:text-pending-text in-data-[tone=bad]:bg-surface in-data-[tone=bad]:text-bad-text",
);
/** The file, what it holds, its encryption. */
export const SX_FACTS = "m-0 flex flex-wrap gap-x-4 gap-y-[0.3rem] text-xs [&>div]:flex [&>div]:min-inline-0 [&>div]:items-baseline [&>div]:gap-[0.4rem] [&_dt]:text-muted [&_dd]:m-0 [&_dd]:[overflow-wrap:anywhere]";
/** Set a password: two fields side by side, stacked when narrow. */
export const SX_PWSET = cx(
  "grid grid-cols-[repeat(auto-fit,minmax(min(13rem,100%),1fr))] gap-x-3 gap-y-2 rounded-sm border border-border bg-bg p-3",
  "[&_.ui-text-field]:inline-full [&>.sx-wide]:col-span-full [&>.sx-wide]:m-0",
);
export const SX_WARN = "flex items-start gap-2 rounded-sm border border-pending-border bg-pending-bg px-3 py-2 text-xs text-pending-text [&_.ui-glyph]:mbs-[0.1rem] [&_.ui-glyph]:flex-none";
export const SX_LIST = "m-0 flex list-none flex-col p-0";
export const SX_ITEM = cx(
  "grid grid-cols-[1.6rem_minmax(0,1fr)_auto] items-center gap-x-3 gap-y-1 border-bs border-border py-2 text-sm first:border-bs-0",
  "@max-[35rem]/page:grid-cols-[1.6rem_minmax(0,1fr)] @max-[35rem]/page:[&>.sx-acts]:col-start-2",
);
export const SX_REF = "font-mono text-xs [overflow-wrap:anywhere]";

/* ---------- The unlock prompt ---------- */

export const SX_WHO = "flex items-center gap-2 rounded-sm bg-surface-2 px-3 py-2 text-sm";
export const SX_ERR = "text-xs font-semibold text-bad-text";
export const SX_FIELD_WIDE = "flex flex-col gap-1 text-xs text-muted [&_.ui-text-field]:inline-full [&_.ui-text-field[aria-invalid=true]]:border-bad-text [&_.ui-text-field[aria-invalid=true]]:bg-bad-bg";
export const SX_DIALOG_ACTS = "flex flex-wrap items-center justify-end gap-2";

/* ---------- A secret setting ---------- */

export const SX_SECSET = "flex flex-wrap items-center justify-end gap-2 @max-[35rem]/page:justify-start";
export const SX_DOTS = "font-mono text-[0.75rem] leading-none tracking-[0.05em] text-muted";
export const SX_EDIT = cx(
  "col-span-full flex flex-wrap items-center gap-2 rounded-sm border border-border bg-bg px-3 py-2",
  "[&_.ui-text-field]:min-inline-0 [&_.ui-text-field]:flex-[1_1_16rem] [&_.ui-text-field]:font-mono [&>p]:m-0 [&>p]:basis-full",
);
/** A setting row that may open its editor under it. */
export const SX_SECROW = cx(
  "grid grid-cols-[minmax(0,1fr)_auto] items-center gap-3 border-bs border-border py-3 text-sm first-of-type:border-bs-0 [&>*>b]:font-semibold",
  "@max-[35rem]/page:grid-cols-[minmax(0,1fr)]",
);

/* ---------- The locked line in a conversation ---------- */

export const SX_LOCKED_LINE = cx(
  "flex flex-wrap items-center gap-2 rounded-md border border-pending-border bg-pending-bg px-[0.6rem] py-[0.35rem] text-xs",
  "[&>.ui-glyph]:text-pending-text",
);
export const SX_UNLOCKED_LINE = "m-0 rounded-sm border border-ok-border bg-ok-bg px-[0.6rem] py-[0.35rem] text-xs text-ok-text";

/* ---------- The `secret` card's value lines ---------- */

export const SX_SHOWN = "flex items-center gap-2 rounded-sm border border-border-strong bg-bg px-[0.55rem] py-[0.3rem] font-mono text-[0.75rem] leading-[1.5] text-text [overflow-wrap:anywhere]";
export const SX_COPIED = "flex flex-wrap items-center gap-2 rounded-sm border border-ok-border bg-ok-bg px-[0.55rem] py-[0.3rem] text-[0.75rem] leading-[1.5] text-ok-text";
export const SX_CARD_LOCKED = "flex flex-wrap items-center gap-2 rounded-sm border border-pending-border bg-pending-bg px-[0.55rem] py-[0.3rem] text-[0.75rem] leading-[1.5] text-pending-text";
export const SX_LEFT = "ms-auto text-[0.66rem] text-muted tabular-nums";
/** The same, on a coloured line (Copied): its colour. */
export const SX_LEFT_ON = "ms-auto text-[0.66rem] tabular-nums";

/* ---------- Plugin process states ---------- */

export const SX_PSTATE = "inline-flex flex-wrap items-center gap-[0.4rem] text-xs text-muted [&_b]:font-semibold [&_b]:text-text data-[state=failed]:[&_b]:text-bad-text";
export const SX_DOT_IDLE = "inline-block inline-[8px] block-[8px] flex-none rounded-[50%] border-[1.5px] border-muted";
export const SX_DOT_FAIL = "inline-block inline-[8px] block-[8px] flex-none rounded-[50%] bg-bad-text";
export const SX_DOT_OFF = "inline-block inline-[8px] block-[8px] flex-none rounded-[50%] bg-border-strong";
export const SX_PLIST = "m-0 flex list-none flex-col p-0";
export const SX_PROW = cx(
  "grid grid-cols-[minmax(7rem,9rem)_minmax(0,1fr)_auto] items-center gap-x-3 gap-y-1 border-bs border-border py-2 text-sm first:border-bs-0 [&>b]:font-semibold",
  "@max-[35rem]/page:grid-cols-[minmax(0,1fr)_auto] @max-[35rem]/page:[&>.sx-pstate]:col-span-full @max-[35rem]/page:[&>.sx-pstate]:row-start-2",
);
export const SX_KEEP = "inline-block rounded-pill border border-border-strong bg-surface px-[0.45rem] py-[0.05rem] text-xs font-medium text-text";
/** A stopped-idle plugin's status items: still there, dimmed. */
export const SX_IDLE_ITEM = "opacity-55 grayscale";

/* ---------- Programs: detected path, version, state ---------- */

export const SX_PROGS = "m-0 flex list-none flex-col gap-2 p-0";
export const SX_PROG = cx(
  "grid grid-cols-[1.6rem_minmax(0,1fr)_auto] items-start gap-x-3 gap-y-1 rounded-sm border border-border bg-surface px-3 py-2 text-sm",
  "[&>.ui-glyph]:mx-auto [&>.ui-glyph]:mbs-[0.15rem] [&>.ui-glyph]:text-muted",
  "data-[tone=bad]:border-bad-border data-[tone=bad]:bg-bad-bg data-[tone=warn]:border-pending-border data-[tone=warn]:bg-pending-bg",
);
export const SX_PROG_PATH = "font-mono text-[0.72rem] [overflow-wrap:anywhere]";
export const SX_DETECT = "flex flex-wrap items-center gap-x-3 gap-y-2 text-xs text-muted";

/* ---------- Usage ---------- */

export const SX_TILES = "grid grid-cols-[repeat(auto-fill,minmax(9rem,1fr))] gap-2";
export const SX_TILE = cx(
  "flex min-inline-0 flex-col gap-[0.15rem] rounded-sm border border-border bg-surface px-3 py-2",
  "data-[tone=bad]:border-bad-border data-[tone=bad]:[&>.sx-v]:text-bad-text",
);
export const SX_TILE_K = "flex items-center gap-[0.35rem] text-xs text-muted";
export const SX_TILE_V = "sx-v text-lg leading-[1.2] font-bold tabular-nums";
export const SX_TILE_B = "text-xs text-muted tabular-nums";
export const SX_USE_HEAD = "flex flex-wrap items-center gap-x-3 gap-y-2 [&_h2]:me-auto";
export const SX_USE_FOOT = "flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted";
