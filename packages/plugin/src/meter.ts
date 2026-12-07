// The meters and status family (wiki: UI lib gaps › Meters and status): a labelled bar `ui-meter`, a
// radial `ui-gauge`, a state dot `ui-status-dot`, a state badge `ui-status` and the self-updating
// `ui-time`; `ui-progress` also takes a threshold and segments (display.ts). The view sends numbers
// and states, never colours or markup: the shell draws, and `ui-time` ticks in the shell, so a view
// never redraws for a clock. Their entries in `ComponentProps`, `ComponentEvents` and `COMPONENTS`
// are in components.ts. The state vocabulary and its maps are here too, so every plugin names a
// state the same way and reads the same tone and icon from it.

import type { Tone } from "./contract.js";

/**
 * One state vocabulary for a run, a task, a container, a scan: `idle` (never run, off), `pending`
 * (queued, starting, waiting for the person), `running`, `stopping`, `succeeded`, `failed`,
 * `stopped` (ended by a stop, not by an error), `warning` (needs a look, out of date) and `error`
 * (broken, unavailable).
 */
export type StatusState = "idle" | "pending" | "running" | "stopping" | "succeeded" | "failed" | "stopped" | "warning" | "error";

/** The states, in the order of the type. */
export const STATUS_STATES = ["idle", "pending", "running", "stopping", "succeeded", "failed", "stopped", "warning", "error"] as const satisfies readonly StatusState[];

/** The tone of each state: what `ui-status` and `ui-status-dot` draw it in. */
export const STATE_TONE: Readonly<Record<StatusState, Tone>> = {
  idle: "neutral",
  pending: "warning",
  running: "primary",
  stopping: "warning",
  succeeded: "success",
  failed: "danger",
  stopped: "neutral",
  warning: "warning",
  error: "danger",
};

/** The icon of each state, a Lucide name the shell draws; also what `ui-status` shows before its text. */
export const STATE_ICON: Readonly<Record<StatusState, string>> = {
  idle: "circle",
  pending: "clock",
  running: "loader",
  stopping: "loader",
  succeeded: "circle-check",
  failed: "circle-x",
  stopped: "circle-stop",
  warning: "triangle-alert",
  error: "circle-alert",
};

/** Whether `value` is one of the {@link STATUS_STATES}. */
export function isStatusState(value: unknown): value is StatusState {
  return typeof value === "string" && (STATUS_STATES as readonly string[]).includes(value);
}

/** The tone of a state; `neutral` for a word that is no state. */
export function toneOfState(state: unknown): Tone {
  return isStatusState(state) ? STATE_TONE[state] : "neutral";
}

/** The icon of a state; the idle circle for a word that is no state. */
export function iconOfState(state: unknown): string {
  return isStatusState(state) ? STATE_ICON[state] : STATE_ICON.idle;
}

/** The most segments a `ui-progress` or `ui-meter` draws; the rest are dropped. */
export const MAX_SEGMENTS = 12;

/**
 * One part of a segmented bar: `value` units of the bar's `max`, in `tone` (the accent's when
 * absent), `label` its tooltip. Segments are drawn in order from the start and together never pass
 * `max`.
 */
export interface ProgressSegment {
  value: number;
  tone?: Tone;
  label?: string;
}

/**
 * A labelled meter: `label` and `text` (the reading, `62%` or `5.1 of 16 GB`) are drawn, unlike a
 * `ui-progress`'s label, and the bar is the same: `value` out of `max` (100 when absent or not
 * above 0), `segments` instead of `value` for a bar in parts, `threshold` a mark at that value
 * (a limit, an alert level) in the bar's units, `tone` the bar's colour. A view that wants the
 * bar to turn red past the mark sets `tone` itself. `size` `small` draws a slimmer bar.
 */
export interface MeterProps {
  label: string;
  value?: number | null;
  max?: number;
  tone?: Tone;
  threshold?: number;
  segments?: ProgressSegment[];
  text?: string;
  size?: "small" | "regular";
}

/**
 * A radial gauge: a ring filled by `value` out of `max` (as {@link MeterProps}), `threshold` a
 * tick on it, `tone` its colour, `text` the reading in its middle (`62%`). `label` is its
 * accessible name and is drawn under the ring when `showLabel` is true. `size` `small` 48 px,
 * regular 72 px, `large` 112 px.
 */
export interface GaugeProps {
  label: string;
  value?: number | null;
  max?: number;
  tone?: Tone;
  threshold?: number;
  text?: string;
  showLabel?: boolean;
  size?: "small" | "regular" | "large";
}

/**
 * A small dot in the colour of a state: `state` (the tone and shape of {@link STATE_TONE}) or a bare
 * `tone`. Colour is never alone: `label` is its accessible name and its tooltip (`Running`), so
 * say what the colour means. A `running` or `stopping` dot pulses, still under reduced motion.
 */
export interface StatusDotProps {
  label: string;
  state?: StatusState;
  tone?: Tone;
}

/**
 * A badge for a state, on the one vocabulary: its tone and icon come from `state`
 * ({@link STATE_TONE}, {@link STATE_ICON}), its words are its children (text, as a `ui-badge`'s;
 * the shell's own word for the state when there are none). `detail` is a second, quieter part
 * after them (`12 min`, `exit 1`). `icon` replaces the state's icon.
 */
export interface StatusProps {
  state: StatusState;
  detail?: string;
  icon?: string;
}

/** What a `ui-time` shows. */
export type TimeMode = "relative" | "duration" | "countdown";

/** The modes, in the order of the type. */
export const TIME_MODES = ["relative", "duration", "countdown"] as const satisfies readonly TimeMode[];

/**
 * A time that keeps itself right, ticking in the shell (a view sends the moment once, never a
 * redraw). `at` is a moment in milliseconds since the epoch. `mode`:
 * - `relative` (the default): how long ago `at` was, or how long until it (`4 s ago`, `in 2 min`),
 *   in the person's language, changing as often as its smallest unit needs;
 * - `duration`: the time from `at` to now (`1 h 4 min`), or to `until` when set, which stops it
 *   (a run's length);
 * - `countdown`: the time from now to `at` (`2 min 5 s`); once past it shows `done` when set, else `0 s`.
 *
 * `precision` `second` (the default for `duration` and `countdown`) counts seconds, `minute`
 * rounds down to minutes. The tooltip is the date and time of `at` in full. A missing or
 * non-finite `at` draws nothing. `label` is not set: the text is the node's accessible name.
 */
export interface TimeProps {
  at: number;
  mode?: TimeMode;
  until?: number;
  done?: string;
  precision?: "second" | "minute";
}
