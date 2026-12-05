// What a plugin asks for, as Tailwind class lists (src/styles/tailwind.css): the grant list of the
// add-plugin card and the Add confirmation (GrantList), the permission-refused card, a store page's
// Permissions, and the warnings on a file root the plugin cannot start with here (UnusableNote).
// The sandbox's lines and labels draw no mockup: the line takes the muted tone, the labels the
// pending and bad tones (wiki: Plugin sandbox › What the add card says).
//
// An icon (the library's Glyph, `ui-glyph`) is 1em; a list that resizes one ends in `!`, over Glyph's own size.

import { cx } from "../lib/native";

/** One plugin's grants. `pgrant`: the add-plugin card spaces two of them (ui/cards/AddPluginCard.tsx). */
export const PGRANT = "pgrant flex flex-col gap-1 rounded-sm border border-border bg-surface p-2";
export const PGRANT_HEAD = "flex flex-wrap items-center gap-2 text-sm [&_b]:font-semibold";

/** The rows: what it reaches (a dt with its icon), then the chips. */
export const PERMS = cx(
  "m-0 grid grid-cols-[5.2rem_minmax(0,1fr)] items-baseline gap-x-2 gap-y-[0.3rem] text-xs",
  "[&_dt]:inline-flex [&_dt]:items-center [&_dt]:gap-[0.3rem] [&_dt]:font-semibold [&_dt]:whitespace-nowrap [&_dt]:text-muted",
  "[&_dd]:m-0 [&_dd]:flex [&_dd]:min-inline-0 [&_dd]:flex-wrap [&_dd]:items-baseline [&_dd]:gap-x-[0.35rem] [&_dd]:gap-y-[0.25rem]",
);
/** A row with nothing: "no network". */
export const PERMS_NONE = "text-muted italic";

/** A chip stays on one line when it fits; in a narrow card it wraps inside itself rather than being cut. */
const PCHIP_BASE = cx(
  "inline-block min-inline-0 max-inline-full rounded-[4px] border px-[0.4rem] font-mono text-[0.7rem] leading-[1.6] [overflow-wrap:anywhere]",
  "[&_i]:ms-[0.25rem] [&_i]:font-sans [&_i]:text-muted [&_i]:not-italic",
);
export const PCHIP = cx(PCHIP_BASE, "border-border bg-bg text-text");
/** A file root the plugin could not start with here (`unusableHere`). */
export const PCHIP_UNUSABLE = cx(PCHIP_BASE, "border-bad-border bg-bg text-text");
/** The refused target on the permission-refused card. */
export const PCHIP_BIG = cx(PCHIP_BASE, "border-bad-border bg-bad-bg font-semibold text-bad-text");

/** A sentence of the `host` line ("Can put things on your clipboard"): plain text, not a mono chip. */
export const PHOST = "min-inline-0 text-xs text-text [overflow-wrap:anywhere]";

/** A chip and what is flagged on it; a flagged program takes its own line with its labels. */
export const PITEM = "contents";
export const PITEM_FLAGGED = "flex min-inline-0 basis-full flex-wrap items-baseline gap-x-[0.35rem] gap-y-[0.25rem]";
export const PLABELS = "inline-flex flex-wrap items-baseline gap-[0.25rem]";
const PLABEL_BASE = "rounded-pill border px-[0.4rem] text-[0.66rem] font-bold";
export const PLABEL = cx(PLABEL_BASE, "border-pending-border bg-pending-bg text-pending-text");
export const PLABEL_BIG = cx(PLABEL_BASE, "border-bad-border bg-bad-bg text-bad-text");

/** "Runs in the Papote sandbox…" under the head. */
export const SANDBOX_NOTE = "m-0 flex items-center gap-[0.35rem] text-xs text-muted [&_.ui-glyph]:inline-[0.9rem]! [&_.ui-glyph]:block-[0.9rem]!";

/** The note beside an unusable root, and the line under the roots. */
export const PWARN = "inline-flex items-center gap-[0.25rem] text-xs text-bad-text [&_.ui-glyph]:inline-[0.9rem]! [&_.ui-glyph]:block-[0.9rem]!";
export const PWARN_LINE = cx(
  "m-0 flex items-start gap-[0.35rem] rounded-sm border border-bad-border bg-bad-bg px-2 py-1 text-xs text-bad-text [overflow-wrap:anywhere]",
  "[&_.ui-glyph]:mbs-[0.1rem] [&_.ui-glyph]:inline-[0.9rem]! [&_.ui-glyph]:block-[0.9rem]!",
);
