// Settings › Notifications' own look (mockup generic/notifications.html, the `.nk`, `.nt-*`
// rules of its styles.css), as Tailwind class lists. The page's narrow layout follows the page's
// own width (`@max-regular/page:`), as the other Settings pages do; the kinds table answers its own
// container (`nk`), which is narrower than the page beside the conversations panel.

import { cx } from "../lib/native";

/** The kinds' table, its own container. */
export const NK = "@container/nk";
/** The event, then its Toast, Sound and Desktop columns; one column under 40rem. */
const NK_GRID = cx(
  "grid grid-cols-[minmax(0,1fr)_4rem_minmax(13rem,16rem)_4.5rem] items-center gap-3",
  "@max-[40rem]/nk:grid-cols-[minmax(0,1fr)] @max-[40rem]/nk:gap-0",
);
export const NK_HEAD = cx(
  NK_GRID,
  "border-be border-border pbe-2 text-xs font-bold text-muted @max-[40rem]/nk:hidden",
);
export const NK_ROW = cx(NK_GRID, "py-3 text-sm [&+&]:border-bs [&+&]:border-border");
export const NK_KIND = "flex min-inline-0 items-start gap-3 @max-[40rem]/nk:pbe-2 [&_b]:text-sm [&_b]:font-semibold";
export const NK_CELL = "flex min-inline-0 items-center gap-2 @max-[40rem]/nk:min-block-[44px] @max-[40rem]/nk:ps-[calc(1.55rem+var(--space-3))]";
/** A cell's name, shown only on a narrow page where the column heads are gone. */
export const NK_LABEL = "hidden flex-1 text-muted @max-[40rem]/nk:inline";
export const NK_LABEL_SOUND = "hidden inline-[3.2rem] flex-none text-muted @max-[40rem]/nk:inline";
/** Its sound off: the picker in the muted colour (still readable, still changeable). */
export const NK_SOUND_SELECT = "min-inline-0 flex-1 data-off:text-muted";
export const NK_FOOT = "flex items-start gap-2 border-bs border-border pbs-2 text-xs text-muted [&_.ui-glyph]:mbs-[0.1rem]";

/** Do not disturb: off with its three ways to turn it on, or on with Turn off. */
export const DND_OFF = "flex flex-wrap items-center gap-x-3 gap-y-2 text-sm";
export const DND_ON = "flex flex-wrap items-center gap-x-3 gap-y-2 rounded-sm bg-accent-soft p-3 text-sm text-accent-text [&_.ui-glyph]:inline-[1.1rem] [&_.ui-glyph]:block-[1.1rem]";
export const DND_UNTIL = "inline-flex items-center gap-2 text-sm [&_.ui-text-field]:px-[0.4rem] [&_.ui-text-field]:py-[0.2rem]";
export const SUB = "text-xs text-muted";

/** The kinds card's title row: the h2, then its "?" (NotificationColumnsHelp.tsx). */
export const NK_TITLE = "flex items-center gap-1";
/** The "?": muted until hovered, focused or open, as Explain's; as tall as the title's line. */
export const NK_HELP = "-my-1 inline-flex flex-none opacity-55 hover:opacity-100 focus-within:opacity-100 has-[[aria-expanded=true]]:opacity-100";
/** What each column means: its name in bold, then its words. */
export const NK_HELP_LIST = "m-0 flex flex-col gap-2 text-sm [&_dt]:font-semibold [&_dd]:m-0 [&_dd]:text-muted";

/** A line of the Sounds card: its words, its control. */
export const LINE = "flex flex-wrap items-center gap-x-3 gap-y-2 text-sm @max-regular/page:min-block-[44px]";
export const VOLUME = "flex items-center gap-2 text-muted [&_.ui-glyph]:inline-[0.85rem] [&_.ui-glyph]:block-[0.85rem] @max-regular/page:[&_.ui-slider]:inline-[9rem]";
export const VOLUME_OUT = "min-inline-[2.2rem] text-xs text-text tabular-nums";

/** The workspaces' list. */
export const WS_LIST = "m-0 flex list-none flex-col p-0";
export const WS_ITEM = "flex items-center gap-3 py-2 text-sm [&+&]:border-bs [&+&]:border-border @max-regular/page:min-block-[44px] [&>b]:min-inline-0 [&>b]:flex-1 [&>b]:font-semibold";

/** A permission line under the kinds: what desktop notifications can do here. */
export const PERMISSION = "flex flex-wrap items-center gap-2 rounded-sm border border-border bg-surface-2 px-3 py-2 text-xs";

/** Notifications on this device: its buttons, and what the last press came to. */
export const DEVICE_ACTIONS = "flex flex-wrap items-center gap-2 @max-regular/page:[&_button]:min-block-[44px]";
export const DEVICE_NOTE = "m-0 text-xs text-muted data-bad:text-bad-text";
