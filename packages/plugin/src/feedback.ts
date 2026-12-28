// The feedback family (wiki: UI lib gaps › Feedback): a callout (banner) with a dismiss button and a
// Details toggle, an error state with Try again, a confirm dialog, a form dialog with an error line
// and a disclosure. Their entries in `ComponentProps`, `ComponentEvents` and `COMPONENTS` are in
// components.ts, componentEvents.ts and componentSpecs.ts.

import type { Tone } from "./contract.js";
import type { ClosePayload } from "./componentShared.js";

/**
 * A callout: a banner that says something about the page (a failure, a warning, a notice). Its
 * children are the message and, after it, actions (buttons, links). `tone` picks its colour and
 * mark (`danger`, `warning`, `success`, `primary`; `neutral` when absent); `icon` replaces the mark
 * (a Lucide name). `title` is a bold first line. `dismissible` draws a close button that sends
 * `dismiss`: the view removes the callout. `details` is a longer text (a stack, a command's
 * output) behind a Details toggle: the shell folds and unfolds it at once and sends `toggle`; the
 * view may set `detailsOpen` back. A danger callout is announced as an alert, the others as a status.
 */
export interface CalloutProps {
  tone?: Tone;
  title?: string;
  icon?: string;
  dismissible?: boolean;
  details?: string;
  detailsOpen?: boolean;
  /** The words of the close button (its accessible name) and of the Details toggle, closed and open; the shell's English when absent. */
  dismissLabel?: string;
  detailsLabel?: string;
  hideDetailsLabel?: string;
}

/** The events of a `ui-callout`. */
export interface CalloutEvents {
  /** The close button was pressed. */
  dismiss: null;
  /** The Details toggle was pressed; `open` is the state it now shows. */
  toggle: { open: boolean };
}

/**
 * An error state, a `ui-empty` for what went wrong: a danger mark, `title` ("The wiki could not be
 * read"), the `text` (the reason) and a **Try again** button (`retryLabel` words it) that sends
 * `retry`. Without `retryLabel` and a listener for `retry` no button is drawn. The children are
 * further actions, drawn after it.
 */
export interface ErrorStateProps {
  title: string;
  text?: string;
  icon?: string;
  retryLabel?: string;
}

/** The events of a `ui-error-state`. */
export interface ErrorStateEvents {
  /** Try again was pressed. */
  retry: null;
}

/**
 * A confirm dialog: a modal question with two answers. `title` is the question, `text` what it
 * means, the children (optional) more of the body. The confirm button (`confirmLabel`, "OK" when
 * absent) is in `tone` (`danger` for a destructive answer); Cancel (`cancelLabel`) and Escape send
 * `close`. The view owns `open`: the shell closes it at once on `close`, and on `confirm` the view
 * closes it. `busy` disables both buttons while the work runs.
 */
export interface ConfirmProps {
  open?: boolean;
  title: string;
  text?: string;
  confirmLabel?: string;
  cancelLabel?: string;
  tone?: Tone;
  busy?: boolean;
}

/** The events of a `ui-confirm`. */
export interface ConfirmEvents {
  confirm: null;
  close: ClosePayload;
}

/**
 * A form dialog: a modal with the children as its fields, an `error` line (what the last try said,
 * announced as an alert; none when absent) and two buttons, `submitLabel` ("Save" when absent) and
 * Cancel (`cancelLabel`). Enter in a field and the submit button send `submit`; Cancel, Escape and
 * the close button send `close`. The view owns `open`: on `submit` it validates, then closes the
 * dialog or sets `error`. `busy` disables the buttons and shows a spinner while the work runs.
 * `submitDisabled` holds the submit button while the fields are not valid. `cause`: what made the
 * `error` (the caught error's message), for a failure to look into: only with it does the shell
 * offer **Investigate** under the error; a validation message ("Give it a name") carries none.
 */
export interface FormDialogProps {
  open?: boolean;
  title: string;
  size?: "small" | "regular";
  error?: string;
  cause?: string;
  submitLabel?: string;
  cancelLabel?: string;
  tone?: Tone;
  busy?: boolean;
  submitDisabled?: boolean;
}

/** The events of a `ui-form-dialog`. */
export interface FormDialogEvents {
  submit: null;
  close: ClosePayload;
}

/**
 * A disclosure: a heading line (`label`, an optional `icon`, an optional `detail` after it in muted
 * text) that folds and unfolds its children. The shell shows the toggle at once and sends `toggle`;
 * the view may set `open` back. `open` is closed when absent.
 */
export interface DisclosureProps {
  label: string;
  open?: boolean;
  icon?: string;
  detail?: string;
}

/** The events of a `ui-disclosure`. */
export interface DisclosureEvents {
  toggle: { open: boolean };
}
