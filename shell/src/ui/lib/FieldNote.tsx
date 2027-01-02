// The text under a field (`hint` and `error` of the forms family), and the frame the new fields
// share: a visible label above, the field, then the note. An error says what is wrong in the danger
// colour and is announced when it appears; a hint is quiet text. When both are given only the
// error is drawn. The field names the note with `aria-describedby`, and an error marks it invalid.

import { Show, type JSX } from "solid-js";
import { cx } from "./native";

export interface Notes {
  hint?: string;
  error?: string;
}

/** The attributes that tie a field to its note `id`: nothing when there is none. */
export function noteAttrs(id: string, notes: Notes): { "aria-describedby"?: string; "aria-invalid"?: "true" } {
  if (notes.error !== undefined) return { "aria-describedby": id, "aria-invalid": "true" };
  return notes.hint !== undefined ? { "aria-describedby": id } : {};
}

/** The hint or the error line, drawn under a field. */
export function FieldNote(props: Notes & { id: string }) {
  const text = () => props.error ?? props.hint;
  return (
    <Show when={text()}>
      {(t) => (
        <p
          id={props.id}
          class={cx("ui-field-note m-0 text-xs [overflow-wrap:anywhere]", props.error !== undefined ? "text-bad-text" : "text-muted")}
          role={props.error !== undefined ? "alert" : undefined}
          data-error={props.error !== undefined ? "true" : undefined}
        >
          {t()}
        </p>
      )}
    </Show>
  );
}

/** A field with its label above (unless hidden) and its note below; a frame of its own, so the note stays with the field in any parent. */
export function FieldFrame(props: Notes & { id: string; label: string; labelHidden?: boolean; children: JSX.Element }) {
  return (
    <div class="ui-field-frame flex min-inline-0 flex-col gap-[0.2rem]">
      <Show when={props.labelHidden !== true}>
        <span class="ui-field-label text-xs text-muted">{props.label}</span>
      </Show>
      {props.children}
      <FieldNote id={props.id} hint={props.hint} error={props.error} />
    </div>
  );
}

/**
 * A box that grows in its row: a field, `Noted`'s column, a `ui-row` with `grow` (layout.tsx). In a
 * row that wraps (`data-wrap`) it asks for 14rem: with less room left it takes the next line, where
 * it may still shrink. Only as the row's own child, or through `Noted` with no box (`contents`): a
 * field in its column with a note, or in a row that does not wrap (a growing row inside a wrapping
 * one), has no basis, and fills what it stands in.
 */
export const GROW = "flex-1 min-inline-0 [[data-wrap]>&]:basis-[14rem] [[data-wrap]>.contents>&]:basis-[14rem]";

/**
 * Puts `children` and a note in a column when there is a note; without one the wrapper takes no
 * box (`display: contents`), so the field lays out as before. The wrapper is always there, so a
 * note that appears while the person types does not draw the field again and take its focus.
 * `grow`: the field takes the room left in its row; with a note the column does, else the field
 * shrank to its content while an error showed (QA: a search field at a third of its width). In a
 * row that wraps it asks for 14rem, as the field itself does (`GROW`).
 */
export function Noted(props: Notes & { id: string; grow?: boolean; children: JSX.Element }) {
  const noted = () => props.hint !== undefined || props.error !== undefined;
  return (
    <div class={cx("ui-field-noted", noted() ? cx("flex flex-col gap-1", props.grow === true ? GROW : "min-inline-0") : "contents")}>
      {props.children}
      <FieldNote id={props.id} hint={props.hint} error={props.error} />
    </div>
  );
}
