// `ui-chip`'s looks, by tone, size and state (lib/layout.tsx draws it). Pure: the tests read it.

import type { Size, Tone } from "@papote/plugin";
import { DISABLED, TOUCH } from "./look";
import { cx } from "./native";

/**
 * Narrower than its content (a top bar at phone width), it shrinks its label and children, not
 * the icon and caret, and cuts them inside its border with an ellipsis (a detached HEAD's
 * "detached" read "detachec" cut bare) rather than spill over what follows.
 */
export const CHIP = cx(
  "ui-chip inline-flex min-inline-0 items-center overflow-hidden rounded-pill border whitespace-nowrap [&>*]:min-inline-0 [&>*]:overflow-hidden [&>*]:text-ellipsis [&_.ui-icon]:flex-none [&_.ui-icon]:inline-[1rem] [&_.ui-icon]:block-[1rem]",
  DISABLED,
);

/** `large`: the body text's size, weight and colour (a page head, the top bar). */
const CHIP_SIZE: Record<Size, string> = {
  small: "gap-1 px-[0.6rem] py-[0.2rem] text-xs",
  large: "gap-2 px-[0.7rem] py-[0.3rem] text-sm font-semibold",
};

/** The tones drawn filled, border, fill and text of their own (the mockup's `.br-chip.busy` for `warning`). */
const FILLED: Partial<Record<Tone, string>> = {
  warning: "border-pending-border bg-pending-bg text-pending-text",
  danger: "border-bad-border bg-bad-bg text-bad-text",
  success: "border-ok-border bg-ok-bg text-ok-text",
};

/** Border and fill: the accent's when selected or `primary`, the tone's for a filled one. */
function chipFrame(tone: Tone, selected: boolean): string {
  if (selected) return "border-accent bg-accent-soft font-semibold";
  return FILLED[tone] ?? (tone === "primary" ? "border-accent bg-surface" : "border-border bg-surface");
}

/** Text: a filled tone's own (in its frame); the body's on a large chip; else the accent's when selected or `primary`, else muted. */
function chipText(tone: Tone, selected: boolean, size: Size): string {
  if (!selected && FILLED[tone] !== undefined) return "";
  if (size === "large") return "text-text";
  return selected || tone === "primary" ? "text-accent-text" : "text-muted";
}

/** A chip that is a button: a touch target on a phone; the accent on hover and while its menu is open, a filled one's border darkens instead. */
function chipPressable(filled: boolean): string {
  return cx(filled ? "hover:border-current aria-expanded:border-current" : "hover:border-accent hover:text-accent-text aria-expanded:border-accent", TOUCH);
}

export interface ChipLook {
  tone: Tone;
  selected: boolean;
  size: Size;
  pressable: boolean;
  dashed: boolean;
  /** Drawn as one half of a joined pair: `start` the first, `end` the second. */
  join?: ChipJoin;
}

/** Which half of a joined pair of chips a chip is. */
export type ChipJoin = "start" | "end";

/**
 * A joined pair is one rounded block: the first half keeps its end border as the divider, the
 * second drops its start border and both square the edge they share.
 */
const JOINED: Record<ChipJoin, string> = {
  start: "rounded-s-pill rounded-e-none",
  end: "rounded-e-pill rounded-s-none border-s-0",
};

/** The chip's classes. */
export function chipLook(look: ChipLook): string {
  const filled = !look.selected && FILLED[look.tone] !== undefined;
  return cx(
    look.join ? CHIP.replace("rounded-pill", JOINED[look.join]) : CHIP,
    CHIP_SIZE[look.size],
    chipFrame(look.tone, look.selected),
    chipText(look.tone, look.selected, look.size),
    look.dashed && "border-dashed",
    look.pressable && chipPressable(filled),
  );
}

/**
 * The label: the part an ellipsis cuts when the chip is narrower than its content, a name in the
 * body colour on a plain chip (its counts stay muted), semibold but on a dashed chip (the mockup's
 * detached HEAD); `mono` in the code font.
 */
export function chipLabelLook(look: { tone: Tone; selected: boolean; mono: boolean; dashed: boolean }): string {
  const plain = !look.selected && look.tone === "neutral";
  return cx("ui-chip-label min-inline-0 truncate", look.dashed ? "font-medium" : "font-semibold", plain && "text-text", look.mono && "font-mono");
}

/**
 * The caret: muted on a plain chip, the tone's colour on a filled one; at the end edge of a chip
 * wider than its content (a `minWidth`), the content staying at the start.
 */
export function chipCaretLook(tone: Tone, selected: boolean): string {
  return cx("ui-chip-caret ms-auto flex-none text-[0.85em]", !selected && FILLED[tone] !== undefined ? "" : "text-muted");
}

/** `max-inline-size` for a `maxWidth` in rem (already bounded: plugins/components.ts's chipMaxWidthOf). */
export function chipMaxWidthStyle(rem: number | undefined): string | undefined {
  return rem === undefined ? undefined : `${rem}rem`;
}

/**
 * `min-inline-size` for a `minWidth` in rem (bounded by plugins/components.ts's chipMinWidthOf):
 * never wider than `maxWidth`. A plain length: a `100%` in it would count as 0 in a parent sized by
 * its content (the top bar), and reserve nothing.
 */
export function chipMinWidthStyle(rem: number | undefined, max?: number): string | undefined {
  return rem === undefined ? undefined : `${max === undefined ? rem : Math.min(rem, max)}rem`;
}
