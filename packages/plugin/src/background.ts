// Background activities, the view's side of the contract: a view tells the person, in the tray at
// the end of the status bar, of work that takes more than a second or two and that no screen
// shows (an index being built, a sync). Shared by the SDK, which checks before it sends, and the
// shell, which checks again (a worker is untrusted), fills in the view's own workspace and plugin
// (a view never names them) and sends the server's `background.*` methods itself.
//
// They go over the view's ordinary `call`, under handler names no backend can have:
//
//   papote:background.begin  { label, detail?, estimate?, progress? }       answers { id }
//   papote:background.update { id, label?, detail?, estimate?, progress? }  `null` clears a field
//   papote:background.end    { id }
//
// The `id` is the view's own (the shell's name for it in this view), never the server's. A view
// runs at most VIEW_BACKGROUND_MAX at once, and the shell ends what a view left when it goes or
// its worker stops. No permission is needed: an activity only displays.

import type { BackgroundEstimate } from "../../../bindings/BackgroundEstimate.js";

export type { BackgroundEstimate };

/** The handlers the shell answers itself (`shell/src/plugins/viewBackground.ts`). */
export const BACKGROUND_BEGIN = "papote:background.begin";
export const BACKGROUND_UPDATE = "papote:background.update";
export const BACKGROUND_END = "papote:background.end";

/** Most activities one view runs at once; a begin past it is refused. */
export const VIEW_BACKGROUND_MAX = 4;
/** A label is cut at this many characters by the server: a few plain words ("Indexing the wiki"). */
export const BACKGROUND_LABEL_MAX = 80;
/** A detail is cut at this many characters by the server: one more line (a path, a step). */
export const BACKGROUND_DETAIL_MAX = 200;

/** What is known of an activity as it begins. */
export interface BackgroundOptions {
  /** More about it: a path, a step. */
  detail?: string;
  /** When it is expected to end: `{ remainingMs }` from now, or `{ endAt }` in ms since the Unix epoch. */
  estimate?: BackgroundEstimate;
  /** How far it is, from 0 to 1: the tray then draws a bar. */
  progress?: number;
}

/** A change to a running activity: a field left out stays as it is; `null` clears it. */
export interface BackgroundChange {
  label?: string;
  detail?: string | null;
  estimate?: BackgroundEstimate | null;
  progress?: number | null;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

const isCount = (value: unknown): value is number => typeof value === "number" && Number.isFinite(value);

/** An estimate as the server takes it (whole milliseconds), or null when `value` is not one. */
function estimateOf(value: unknown): BackgroundEstimate | null {
  if (!isRecord(value)) return null;
  const { remainingMs, endAt } = value;
  if (isCount(remainingMs) && remainingMs >= 0 && endAt === undefined) return { remainingMs: Math.round(remainingMs) };
  if (isCount(endAt) && remainingMs === undefined) return { endAt: Math.round(endAt) };
  return null;
}

/**
 * The fields of a `begin` or an `update` as the shell sends them on, with nothing else of `args`;
 * or, as a string, why they are refused. A `begin` needs a label and takes no `null`; an `update`
 * may leave the label out and clears the detail, the estimate or the progress with `null`.
 */
export function backgroundFields(args: Record<string, unknown>, mode: "begin" | "update"): BackgroundChange | string {
  const what = `background.${mode}`;
  const clears = (value: unknown) => mode === "update" && value === null;
  const { label, detail, estimate, progress } = args;
  const fields: BackgroundChange = {};
  if (label !== undefined || mode === "begin") {
    if (typeof label !== "string" || label.trim() === "") return `${what}: \`label\` is a few plain words.`;
    fields.label = label;
  }
  if (detail !== undefined) {
    if (clears(detail)) fields.detail = null;
    else if (typeof detail === "string") fields.detail = detail;
    else return `${what}: \`detail\` is a line of text.`;
  }
  if (estimate !== undefined) {
    const read = clears(estimate) ? null : estimateOf(estimate);
    if (read === null && !clears(estimate)) return `${what}: \`estimate\` is { remainingMs } or { endAt }, in milliseconds.`;
    fields.estimate = read;
  }
  if (progress !== undefined) {
    if (clears(progress)) fields.progress = null;
    else if (isCount(progress)) fields.progress = Math.min(1, Math.max(0, progress));
    else return `${what}: \`progress\` is a number from 0 to 1.`;
  }
  return fields;
}
