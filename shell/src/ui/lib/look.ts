// The library's shared looks, as Tailwind class lists (src/styles/tailwind.css). Each class is
// written out whole, here or in its component, never put together from parts (`text-${tone}`):
// Tailwind finds the classes by reading this folder's source, so a built name would draw nothing.
// A design prop maps to its classes through a table in one place; a component joins the lists.

import type { Gap, Tone } from "@papote/plugin";
import { cx } from "./native";

/** On a phone (a compact window) a control is at least 44 px tall: a touch target. */
export const TOUCH = "max-regular:min-block-[44px]";

/** A control that cannot be used now: faded, and the pointer says so. */
export const DISABLED = "disabled:cursor-not-allowed disabled:opacity-45";

/** The same look for a button disabled while it keeps focus, drawn `aria-disabled` (heldDisabled.ts). */
export const DISABLED_HELD = "aria-disabled:cursor-not-allowed aria-disabled:opacity-45";

/**
 * A `<details>` that grows open and shrinks closed, its content fading, in the panel durations of
 * base.css (`--panel-dur`, `--panel-fade`: zero with Settings › Appearance › Animate panels off,
 * the fade alone under reduced motion). A webview without `::details-content` opens it at once. The
 * clip margin keeps a focus ring inside from being cut.
 */
export const DISCLOSURE = cx(
  "[interpolate-size:allow-keywords]",
  "details-content:[block-size:0] details-content:opacity-0 details-content:overflow-clip details-content:[overflow-clip-margin:4px]",
  "details-content:[transition:block-size_var(--panel-dur)_var(--ease-out),opacity_var(--panel-fade)_var(--ease-out),content-visibility_var(--panel-fade)_allow-discrete]",
  "open:details-content:[block-size:auto] open:details-content:opacity-100",
);

/** The focus ring inside the box, for a control its container clips (a list row, a tab, a segment). */
export const FOCUS_INSET = "focus-visible:outline-offset-[-2px]";

/** A directional icon (a chevron that points along the text) turned round in right-to-left text. */
export const MIRROR_RTL = "rtl:-scale-x-100";

/** A text's colour by tone; `neutral` keeps its parent's. */
export const TONE_TEXT: Record<Tone, string> = {
  neutral: "",
  primary: "text-accent-text",
  success: "text-ok-text",
  warning: "text-pending-text",
  danger: "text-bad-text",
};

/** A pill's background and text by tone (`ui-badge`). */
export const TONE_FILL: Record<Tone, string> = {
  neutral: "bg-surface-2 text-text",
  primary: "bg-accent-soft text-accent-text",
  success: "bg-ok-bg text-ok-text",
  warning: "bg-pending-bg text-pending-text",
  danger: "bg-bad-bg text-bad-text",
};

/**
 * A tag's pill (`ui-tag`): the tag input's chips, a conversation's tags in the list. Its user adds
 * the padding; the text inside is a `min-inline-0 truncate` span, so a long tag ends in an ellipsis.
 */
export const TAG_PILL = "ui-tag inline-flex max-inline-full items-center rounded-pill bg-surface-2 text-xs text-text";

/** `gap` 0 to 6: a step of the spacing tokens (`--space-*`). */
export const GAP: Record<Gap, string> = { 0: "gap-0", 1: "gap-1", 2: "gap-2", 3: "gap-3", 4: "gap-4", 5: "gap-5", 6: "gap-6" };

/** An inset step on each axis: `px-*` and `py-*` are padding-inline and padding-block in Tailwind 4. */
const PAD_INLINE: Record<Gap, string> = { 0: "px-0", 1: "px-1", 2: "px-2", 3: "px-3", 4: "px-4", 5: "px-5", 6: "px-6" };
const PAD_BLOCK: Record<Gap, string> = { 0: "py-0", 1: "py-1", 2: "py-2", 3: "py-3", 4: "py-4", 5: "py-5", 6: "py-6" };

/** A stack's or a row's inset, steps of the scale; none when absent. */
export interface Inset {
  pad?: Gap;
  padInline?: Gap;
  padBlock?: Gap;
}

/** The inset's classes: `padInline` and `padBlock` each win over `pad` on their axis; none by default. */
export function inset(own: Inset): string {
  const inline = own.padInline ?? own.pad;
  const block = own.padBlock ?? own.pad;
  return [inline !== undefined && PAD_INLINE[inline], block !== undefined && PAD_BLOCK[block]].filter((c) => typeof c === "string").join(" ");
}

/**
 * A Lucide icon's stroke, for the library's icons (`Icon.tsx`). Each component gives the size in
 * its own list (`[&_.ui-icon]:inline-4`), as the stylesheets sized `.sico` per control.
 */
export const ICON = "ui-icon block flex-none inline-[1.2rem] block-[1.2rem] fill-none stroke-current stroke-[1.75] [stroke-linecap:round] [stroke-linejoin:round]";

/**
 * The shell's own line icons (ui/icons.tsx, and LucideIcon given no class): 1.2rem, the same stroke.
 * `sico` marks them for a parent that sizes them where they stand (`[&_.sico]:inline-[1rem]`, and the
 * keys pass's keys.css). `SICO_STROKE` is the stroke alone, for a size of one's own.
 */
export const SICO_STROKE = "sico block flex-none fill-none stroke-current stroke-[1.75] [stroke-linecap:round] [stroke-linejoin:round]";
export const SICO = "sico block flex-none inline-[1.2rem] block-[1.2rem] fill-none stroke-current stroke-[1.75] [stroke-linecap:round] [stroke-linejoin:round]";

/** An icon in a line of text (`Glyph`): 1em, on the baseline, the same stroke. */
export const GLYPH = "ui-glyph inline-block inline-[1em] block-[1em] flex-none align-[-0.15em] fill-none stroke-current stroke-[1.75] [stroke-linecap:round] [stroke-linejoin:round]";

/** What every overlay is: fixed above the page and the toasts, placed by `style` (overlay.ts). */
export const OVERLAY = "ui-overlay fixed z-60 inset-bs-0 start-0";

/** A floating panel's frame: a menu's, a popover's, a list's (opaque, above the page). */
export const PANEL = "border bg-surface rounded-md shadow-pop";

/** A radio choice's frame, or a check box's with a detail: the accent's tint once checked. */
export const CHOICE_BOX =
  "rounded-sm border border-transparent px-[0.45rem] py-[0.3rem] hover:bg-bg has-checked:border-accent-line has-checked:bg-accent-soft";

/** The control beside its text, the text's lines aligned on the first. */
export const CHOICE_GRID = "grid cursor-pointer grid-cols-[auto_minmax(0,1fr)] items-start gap-x-2 gap-y-0";

/** The text of an option with a second line (radio, check box, list box): label, badge, detail. */
export const CHOICE = {
  text: "ui-choice-text flex flex-col min-inline-0 [overflow-wrap:anywhere]",
  label: "ui-choice-label font-semibold text-text [&_.ui-badge]:align-[1px]",
  detail: "ui-choice-detail text-xs text-muted",
} as const;
