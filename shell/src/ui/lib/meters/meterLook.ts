// The looks of the meters and the status family, every class written whole (look.ts says why):
// the bar's parts and mark, the meter's rows, the gauge's ring, the state dot.

import type { Tone } from "@papote/plugin";

/** A segmented bar: the plain bar's look, its parts side by side. */
export const BAR_SEGMENTED = "ui-progress relative flex block-[6px] overflow-hidden rounded-[2px] bg-surface-2 [&>i]:block [&>i]:block-full";

/** The threshold mark across a bar: a thin line in the text colour, over the fill. */
export const BAR_MARK = "ui-bar-mark absolute inset-bs-0 block-full inline-[2px] bg-text";

/** The plain bar, made the mark's anchor. */
export const BAR_ANCHOR = "relative";

/** A segment's fill, by tone: the accent's for `neutral` and `primary`. */
export const SEGMENT_FILL: Record<Tone, string> = {
  neutral: "bg-accent",
  primary: "bg-accent",
  success: "bg-ok-text",
  warning: "bg-pending-text",
  danger: "bg-bad-text",
};

/** The meter: the label and the reading on one line, the bar under them. */
export const METER = {
  root: "ui-meter flex flex-col gap-1 min-inline-0",
  head: "flex items-baseline justify-between gap-2 text-xs",
  label: "min-inline-0 truncate text-muted",
  text: "shrink-0 tabular-nums text-text",
  small: "[&_.ui-progress]:block-[4px]",
} as const;

/** The gauge: a ring with its reading in the middle, its label under it. */
export const GAUGE = {
  root: "ui-gauge inline-flex flex-col items-center gap-1",
  ring: "relative inline-grid place-items-center",
  svg: "block-full inline-full -rotate-90",
  track: "fill-none stroke-surface-2",
  text: "absolute text-center tabular-nums text-text",
  label: "text-xs text-muted",
  mark: "stroke-text",
} as const;

/** The ring's box by size; the middle's text grows with it. */
export const GAUGE_SIZE = {
  small: { box: "inline-[3rem] block-[3rem]", text: "text-xs" },
  regular: { box: "inline-[4.5rem] block-[4.5rem]", text: "text-sm" },
  large: { box: "inline-[7rem] block-[7rem]", text: "text-lg" },
} as const;

/** The ring's stroke by tone. */
export const GAUGE_STROKE: Record<Tone, string> = {
  neutral: "stroke-accent",
  primary: "stroke-accent",
  success: "stroke-ok-text",
  warning: "stroke-pending-text",
  danger: "stroke-bad-text",
};

/** The state dot, 0.6rem across; a running one pulses unless motion is reduced. */
export const DOT = "ui-status-dot relative inline-block inline-[0.6rem] block-[0.6rem] shrink-0 rounded-full";
export const DOT_PULSE = "animate-pulse motion-reduce:animate-none";

/** The dot's fill by tone: `neutral` is a quiet grey. */
export const DOT_FILL: Record<Tone, string> = {
  neutral: "bg-border-strong",
  primary: "bg-accent",
  success: "bg-ok-text",
  warning: "bg-pending-text",
  danger: "bg-bad-text",
};

/**
 * A badge's quieter second part: set apart by its normal weight alone, in the badge's own text
 * colour, which meets 4.5:1 on the badge's fill in both themes; an opacity would not (3.9:1 on light).
 */
export const STATUS_DETAIL = "font-normal";

/** A time: figures that do not jiggle as they change. */
export const TIME = "ui-time tabular-nums";
