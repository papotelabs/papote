// The looks of the feedback components (callout, disclosure, dialog parts), every class written whole
// (look.ts says why).

import type { Tone } from "@papote/plugin";

/** A callout: a tinted band by tone, the mark first, the message, the actions and the close button. */
export const CALLOUT = {
  box: "ui-callout flex min-inline-0 flex-col gap-2 rounded-md border px-3 py-2 text-sm",
  line: "flex min-inline-0 items-start gap-2",
  mark: "flex flex-none pbs-[0.1rem]",
  body: "flex min-inline-0 flex-1 flex-col gap-1",
  title: "m-0 font-bold [overflow-wrap:anywhere]",
  message: "flex min-inline-0 flex-wrap items-center gap-x-3 gap-y-1 [overflow-wrap:anywhere]",
  actions: "flex flex-none flex-wrap items-center gap-1",
  details: "m-0 max-block-48 overflow-auto rounded-sm bg-surface p-2 font-mono text-xs whitespace-pre-wrap text-text [overflow-wrap:anywhere]",
} as const;

/** The band's colours by tone: the tone's own background and text, a border of the same hue. */
export const CALLOUT_TONE: Record<Tone, string> = {
  neutral: "border-border bg-surface-2 text-text",
  primary: "border-accent-text bg-accent-soft text-accent-text",
  success: "border-ok-text bg-ok-bg text-ok-text",
  warning: "border-pending-text bg-pending-bg text-pending-text",
  danger: "border-bad-text bg-bad-bg text-bad-text",
};

/** The mark a tone draws when the view names no icon. */
export const CALLOUT_ICON: Record<Tone, string> = {
  neutral: "info",
  primary: "info",
  success: "circle-check",
  warning: "triangle-alert",
  danger: "circle-alert",
};

/** A disclosure: a heading line that is a button, its body indented under it. */
export const DISCLOSURE_LOOK = {
  box: "ui-disclosure flex min-inline-0 flex-col gap-1",
  head: "flex min-inline-0 cursor-pointer items-center gap-1 rounded-sm border-0 bg-transparent p-1 text-start text-sm font-semibold text-inherit hover:bg-surface-2",
  caret: "flex flex-none",
  label: "min-inline-0 [overflow-wrap:anywhere]",
  detail: "min-inline-0 text-xs font-normal text-muted [overflow-wrap:anywhere]",
  body: "flex min-inline-0 flex-col gap-2 pis-5",
} as const;

/** The parts of a confirm or form dialog under its title. */
export const FEEDBACK_DIALOG = {
  form: "m-0 flex flex-col gap-3",
  text: "m-0 text-sm [overflow-wrap:anywhere]",
  error: "m-0 flex items-start gap-2 text-sm text-bad-text [overflow-wrap:anywhere]",
  actions: "flex flex-wrap items-center justify-end gap-2",
} as const;
