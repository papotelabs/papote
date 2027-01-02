// The open conversation's header (mockups: conversation/header-redo, "Status line"), as Tailwind
// class lists: two rows at every width. Row 1: Back, the title, Stop, ⋯. Row 2, the status line:
// the state, the agent chip, the folder chip, the tags, and the usage meter at its end. Its own
// container (`cvhead`): the title's two lines follow the head's width, on Home's full page too.

import type { UsageTone } from "../../state/contextUse";
import { cx } from "../lib/native";

export const HEAD = cx(
  "@container/cvhead flex flex-none flex-col gap-[5px] border-be border-border px-2 pbs-[6px] pbe-[7px]",
  "[&_.back-btn]:text-[1.05rem] [&_.back-btn]:text-muted [&_.back-btn:hover]:text-accent-text",
);
/** A secret conversation's header: the warning tint, so it reads as one at a glance. */
export const HEAD_SECRET = "border-pending-border bg-pending-bg";
/** Its badge, level with the title's first line. */
export const HEAD_SECRET_BADGE = "flex-none pbs-[0.35rem]";
/** Row 1: Back, the title, Stop while a turn runs or a card waits, ⋯. */
export const HEAD_TOP = "flex min-inline-0 items-start gap-1";
/** Two lines at most under 28rem, one above; whole in its tooltip. */
export const HEAD_TITLE = cx(
  "m-0 min-inline-0 flex-1 px-[2px] pbs-[0.4rem] text-sm leading-[1.3] font-semibold break-words",
  "line-clamp-2 @min-[28rem]/cvhead:line-clamp-1",
);
/**
 * Row 2: one line of whole items (headFit.tsx makes the ones that do not fit leave). Its parts keep
 * their width; it clips past its end, a little outside it so a focus ring still shows.
 */
export const HEAD_ROW = cx(
  "flex min-inline-0 items-center gap-[6px] px-[2px] text-xs text-muted",
  "overflow-clip [overflow-clip-margin:4px] [&>*]:flex-none [&_.ui-chip]:py-[0.05rem]",
  // The agent's name leaves whole rather than being cut to leave room for the avatar and caret.
  "[&_[data-chip=agent]]:max-inline-[none]",
);
/** While the conversation loads: two blank pills, so the row keeps its height and nothing jumps. */
export const HEAD_ROW_LOADING = "flex min-block-[1.3rem] items-center gap-[6px] px-[2px]";
export const SKELETON_STATE = "block block-[14px] inline-[70px] rounded-pill bg-surface-2";
export const SKELETON_CHIP = "block block-[14px] inline-[130px] rounded-pill bg-surface-2";
/** The tags at the row's end, from 48rem. */
export const HEAD_TAGS = "flex min-inline-0 gap-1";

/* ---------- The usage meter ---------- */

/** The meter's place: the row's end. */
export const METER_PLACE = "ms-auto";
/** Its reading, in its tone: warning from 80%, danger from 95%. */
export const METER: Record<UsageTone, string> = {
  neutral: "inline-flex items-center gap-[5px] tabular-nums whitespace-nowrap text-muted",
  warning: "inline-flex items-center gap-[5px] tabular-nums whitespace-nowrap text-pending-text font-semibold",
  danger: "inline-flex items-center gap-[5px] tabular-nums whitespace-nowrap text-bad-text font-bold",
};
export const METER_SEP = "text-muted";
/** The ring: 13 px, its track and the share drawn in the meter's colour. */
export const RING = "inline-[13px] block-[13px] flex-none -rotate-90";
export const RING_TRACK = "fill-none stroke-border-strong";
export const RING_VALUE = "fill-none stroke-current";

/* ---------- Details ---------- */

export const DETAILS = "flex flex-col gap-2 p-2 text-sm";
export const DETAILS_TITLE = "m-0 text-sm font-semibold [overflow-wrap:anywhere]";
export const DETAILS_SEC = "m-0 mbs-1 border-bs border-border pbs-2 text-xs font-bold text-muted";
/** A label and its value on one line; the value wraps under itself. */
export const DETAILS_KV = "flex min-inline-0 gap-2 text-xs";
export const DETAILS_KEY = "flex-none inline-[4rem] font-medium text-muted";
export const DETAILS_VALUE = "flex min-inline-0 flex-1 flex-col gap-1 tabular-nums";
export const DETAILS_NOTE = "m-0 text-xs text-muted";
export const DETAILS_ROW = "flex min-inline-0 flex-wrap items-center gap-[6px]";
/** The row's last item at its end (Compact, Edit tags…). */
export const DETAILS_END = "ms-auto";
