// The parts Add a source (SourceAddForm) and Edit… (SourceEditDialog) share (wiki: Updates and
// distribution › Sources and the remote catalogue, D13, D16; mockup settings-marketplace's
// `.mk-inline`, `.mk-ferr`, `.mk-confirm`): the badge field with its "shown as" preview, a field's
// refusal on the grid's second column, the confirmation of a new badge (Not now gives the focus
// back to the form's own button; Trust sends again with `confirmBadge`), and the channels.

import { Show } from "solid-js";
import { MAX_SOURCE_BADGE, PAPOTE_BADGE, elidedFingerprint } from "../../state/sourceEdit";
import { sx } from "../../state/sourceStrings";
import { Button, TextField, type Choice } from "../lib";
import { ADD_CONFIRM, ADD_ERR, ADD_HINT, ADD_INLINE, BADGE_ACCENT, BADGE_CUSTOM, MK_FP } from "./marketLook";
import { WithPart } from "./WithPart";

/** The channels a source follows. */
export const CHANNELS: readonly Choice[] = [
  { value: "stable", label: sx("channel.stable") },
  { value: "beta", label: sx("channel.beta") },
];

/** The badge's field and, once it is valid, how it will be shown. Its hint is the form's, at `hintId`. */
export function BadgeInput(props: {
  id: string;
  value: string;
  error: string | null;
  hintId: string;
  disabled?: boolean;
  onInput: (value: string) => void;
  onSubmit?: () => void;
}) {
  const shown = () => props.value.trim();
  return (
    <div class={ADD_INLINE}>
      <TextField
        id={props.id}
        value={props.value}
        placeholder={sx("edit.badgeNone")}
        maxlength={MAX_SOURCE_BADGE}
        disabled={props.disabled ?? false}
        aria-invalid={props.error !== null ? "true" : undefined}
        aria-describedby={props.error !== null ? `${props.id}-err ${props.hintId}` : props.hintId}
        data-field="source-badge"
        onInput={(v) => { props.onInput(v); }}
        onSubmit={() => { props.onSubmit?.(); }}
      />
      <Show when={shown() !== "" && props.error === null}>
        <span class={ADD_HINT} data-part="badge-preview">
          {sx("edit.shownAs")} <span class={BADGE_CUSTOM}>{shown()}</span>
        </span>
      </Show>
    </div>
  );
}

/** A field's refusal, under it in the form's grid (`<id>-err`, which the field names). */
export function FieldError(props: { id: string; field: string; text: string | null }) {
  return (
    <Show when={props.text}>
      {(text) => (
        <>
          <span aria-hidden="true" />
          <span class={ADD_ERR} id={`${props.id}-err`} role="alert" data-error={props.field}>{text()}</span>
        </>
      )}
    </Show>
  );
}

/** "Show <badge> on its plugins?": the root that vouches for it, Not now, and Trust. */
export function BadgeConfirm(props: {
  /** The box's id; its heading and text are `<id>-h` and `<id>-d`. */
  id: string;
  badge: string;
  /** The root's fingerprint, when the source has one. */
  fingerprint: string | null | undefined;
  busy: boolean;
  /** Trust and add, or Trust and save. */
  trust: string;
  notNowRef: (el: HTMLButtonElement) => void;
  onNotNow: () => void;
  onTrust: () => void;
}) {
  return (
    <div class={ADD_CONFIRM} id={props.id} role="alertdialog" aria-labelledby={`${props.id}-h`} aria-describedby={`${props.id}-d`} data-part="badge-confirm">
      <span>
        <b id={`${props.id}-h`}>
          <WithPart text={sx("edit.confirm")} key="badge" part={<span class={props.badge === PAPOTE_BADGE ? BADGE_ACCENT : BADGE_CUSTOM}>{props.badge}</span>} />
        </b>{" "}
        <span id={`${props.id}-d`}>
          {sx("edit.confirmMore")}{" "}
          <Show when={props.fingerprint} fallback={sx("edit.confirmNoRoot")}>
            {(fp) => <WithPart text={sx("edit.confirmRoot")} key="fingerprint" part={<span class={MK_FP}>{elidedFingerprint(fp())}</span>} />}
          </Show>
        </span>
      </span>
      <div class="flex flex-wrap gap-2">
        <Button ref={(el: HTMLButtonElement) => { props.notNowRef(el); }} disabled={props.busy} data-action="badge-not-now" onPress={() => { props.onNotNow(); }}>
          {sx("edit.notNow")}
        </Button>
        <Button tone="primary" disabled={props.busy} data-action="badge-trust" onPress={() => { props.onTrust(); }}>
          {props.trust}
        </Button>
      </div>
    </div>
  );
}
