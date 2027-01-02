// The library's feedback family: `ui-callout`, `ui-confirm`, `ui-form-dialog` and
// `ui-disclosure` of the plugin contract (packages/plugin/src/feedback.ts), for plugin views and the
// shell alike. The caller owns every state (a callout's details, a disclosure's `open`, a dialog's
// `open`); each part calls back and draws what it is given. Named with `keep`, a callout's details
// and a disclosure's fold the person set are kept and win until the caller sets another (keptProp.ts). A dialog that is `busy` (its answer
// on its way) cannot be closed: Escape, the backdrop and Cancel wait for it, and it shows a spinner.

import { Show, createUniqueId, type JSX } from "solid-js";
import { Dynamic } from "solid-js/web";
import type { Tone } from "@papote/plugin";
import { Button, IconButton } from "../Button";
import { Dialog, DialogFooter } from "../Dialog";
import { Icon } from "../Icon";
import { Spinner } from "../layout";
import { MIRROR_RTL } from "../look";
import { cx, toneAttr } from "../native";
import type { CloseReason } from "../Menu";
import { CALLOUT, CALLOUT_ICON, CALLOUT_TONE, DISCLOSURE_LOOK, FEEDBACK_DIALOG } from "./feedbackLook";
import { FEEDBACK_WORDS } from "./feedbackStrings";
import { InvestigateError } from "../../InvestigateButton";
import { useKeptProp } from "../keptProp";
import { readOpen } from "../markdownKept";

/** What a feedback dialog reports when it closes without an answer. */
type DialogClose = Exclude<CloseReason, "select" | "navigate">;

export interface CalloutProps {
  tone?: Tone;
  title?: string;
  /** A Lucide name that replaces the tone's mark. */
  icon?: string;
  /** The message, then the actions. */
  children?: JSX.Element;
  /** Draws the close button when given. */
  onDismiss?: () => void;
  /** A longer text behind a Details toggle; the toggle is drawn when it is not empty. */
  details?: string;
  detailsOpen?: boolean;
  onToggleDetails?: (open: boolean) => void;
  /** The words of the close button and of the Details toggle (a plugin's own); the shell's English when absent. */
  dismissLabel?: string;
  detailsLabel?: string;
  hideDetailsLabel?: string;
  /** The owner's name (useKept.ts): the details the person showed or hid are kept and win over `detailsOpen` until the owner sets another (keptProp.ts). */
  keep?: string;
}

/** A banner: a danger one is an alert, the others a status. */
export function Callout(props: CalloutProps) {
  const tone = () => toneAttr(props.tone);
  const detailsId = createUniqueId();
  const [detailsOpen, setDetailsOpen] = useKeptProp(() => props.keep, "details", () => props.detailsOpen === true, readOpen);
  return (
    <Dynamic component={tone() === "danger" ? "div" : "output"} class={cx(CALLOUT.box, CALLOUT_TONE[tone()])} role={tone() === "danger" ? "alert" : undefined} data-tone={tone()}>
      <div class={CALLOUT.line}>
        <span class={CALLOUT.mark} aria-hidden="true"><Icon name={props.icon ?? CALLOUT_ICON[tone()]} /></span>
        <div class={CALLOUT.body}>
          <Show when={props.title}>{(t) => <p class={CALLOUT.title}>{t()}</p>}</Show>
          <div class={CALLOUT.message}>{props.children}</div>
        </div>
        <div class={CALLOUT.actions}>
          <Show when={props.details}>
            <Button
              emphasis="low"
              size="small"
              aria-expanded={detailsOpen()}
              aria-controls={detailsOpen() ? detailsId : undefined}
              onPress={() => { const next = !detailsOpen(); setDetailsOpen(next); props.onToggleDetails?.(next); }}
            >
              {detailsOpen() ? props.hideDetailsLabel || FEEDBACK_WORDS.detailsHide : props.detailsLabel || FEEDBACK_WORDS.detailsShow}
            </Button>
          </Show>
          <Show when={props.onDismiss}>
            {(dismiss) => <IconButton icon="x" label={props.dismissLabel || FEEDBACK_WORDS.dismiss} onPress={() => { dismiss()(); }} />}
          </Show>
        </div>
      </div>
      <Show when={props.details && detailsOpen()}>
        <pre class={CALLOUT.details} id={detailsId}>{props.details}</pre>
      </Show>
    </Dynamic>
  );
}

export interface ConfirmProps {
  open: boolean;
  title: string;
  text?: string;
  confirmLabel?: string;
  cancelLabel?: string;
  tone?: Tone;
  busy?: boolean;
  /** More of the body, under the text. */
  children?: JSX.Element;
  onConfirm: () => void;
  onClose: (reason: DialogClose) => void;
  "data-node"?: string;
}

/** A dialog's `onClose` that does nothing while `busy`: the answer on its way is not cut off. */
function unlessBusy(props: { busy?: boolean; onClose: (reason: DialogClose) => void }): (reason: DialogClose) => void {
  return (reason) => { if (props.busy !== true) props.onClose(reason); };
}

/** A modal question: a confirm button in `tone` and Cancel. */
export function Confirm(props: ConfirmProps) {
  return (
    <Dialog open={props.open} title={props.title} size="small" data-node={props["data-node"]} closable={props.busy !== true} onClose={unlessBusy(props)}>
      <Show when={props.text}>{(t) => <p class={FEEDBACK_DIALOG.text}>{t()}</p>}</Show>
      {props.children}
      <DialogFooter>
        <Show when={props.busy === true}><Spinner label={FEEDBACK_WORDS.working} /></Show>
        <Button onPress={() => { props.onClose("button"); }} disabled={props.busy === true}>{props.cancelLabel || FEEDBACK_WORDS.cancel}</Button>
        <Button tone={props.tone ?? "primary"} disabled={props.busy === true} onPress={() => { props.onConfirm(); }}>
          {props.confirmLabel || FEEDBACK_WORDS.confirm}
        </Button>
      </DialogFooter>
    </Dialog>
  );
}

export interface FormDialogProps {
  open: boolean;
  title: string;
  size?: "small" | "regular";
  error?: string;
  /** What made `error` (a caught error's message): Investigate is offered only with it, not on a validation message. */
  cause?: string;
  submitLabel?: string;
  cancelLabel?: string;
  tone?: Tone;
  busy?: boolean;
  submitDisabled?: boolean;
  /** The fields. */
  children?: JSX.Element;
  onSubmit: () => void;
  onClose: (reason: DialogClose) => void;
  "data-node"?: string;
}

/** A modal form: the fields, an error line, Submit (Enter in a field too) and Cancel. */
export function FormDialog(props: FormDialogProps) {
  return (
    <Dialog open={props.open} title={props.title} size={props.size} data-node={props["data-node"]} closable={props.busy !== true} onClose={unlessBusy(props)}>
      <form
        class={FEEDBACK_DIALOG.form}
        onSubmit={(e) => {
          e.preventDefault();
          if (props.busy !== true && props.submitDisabled !== true) props.onSubmit();
        }}
      >
        {props.children}
        <Show when={props.error}>
          {(message) => (
            <>
              <p class={FEEDBACK_DIALOG.error} role="alert">
                <Icon name="circle-alert" />
                <span>{message()}</span>
              </p>
              <Show when={props.cause}>
                {(cause) => <InvestigateError surface="workspace" area={`Form dialog: ${props.title}`} message={message()} details={{ Cause: cause() }} />}
              </Show>
            </>
          )}
        </Show>
        <DialogFooter>
          <Show when={props.busy === true}><Spinner label={FEEDBACK_WORDS.working} /></Show>
          <Button disabled={props.busy === true} onPress={() => { props.onClose("button"); }}>{props.cancelLabel || FEEDBACK_WORDS.cancel}</Button>
          <Button type="submit" tone={props.tone ?? "primary"} disabled={props.busy === true || props.submitDisabled === true}>
            {props.submitLabel || FEEDBACK_WORDS.submit}
          </Button>
        </DialogFooter>
      </form>
    </Dialog>
  );
}

export interface DisclosureProps {
  label: string;
  open: boolean;
  icon?: string;
  detail?: string;
  children?: JSX.Element;
  onToggle: (open: boolean) => void;
  /** The owner's name (useKept.ts): the fold the person set is kept and wins over `open` until the owner sets another (keptProp.ts). */
  keep?: string;
}

/** A heading button that folds and unfolds its children. */
export function Disclosure(props: DisclosureProps) {
  const bodyId = createUniqueId();
  const [open, setOpen] = useKeptProp(() => props.keep, "open", () => props.open, readOpen);
  return (
    <div class={DISCLOSURE_LOOK.box}>
      <button type="button" class={DISCLOSURE_LOOK.head} aria-expanded={open()} aria-controls={open() ? bodyId : undefined} onClick={() => { const next = !open(); setOpen(next); props.onToggle(next); }}>
        <span class={DISCLOSURE_LOOK.caret} aria-hidden="true"><Icon name={open() ? "chevron-down" : "chevron-right"} class={open() ? undefined : MIRROR_RTL} /></span>
        <Show when={props.icon}>{(name) => <Icon name={name()} />}</Show>
        <span class={DISCLOSURE_LOOK.label}>{props.label}</span>
        <Show when={props.detail}>{(d) => <span class={DISCLOSURE_LOOK.detail}>{d()}</span>}</Show>
      </button>
      <Show when={open()}>
        <div class={DISCLOSURE_LOOK.body} id={bodyId}>{props.children}</div>
      </Show>
    </div>
  );
}
