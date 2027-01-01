// `ui-number-field`: a field for a number, typed or stepped with ↑ ↓. The text stays as typed until
// the field is left or Enter is pressed; then it is read, kept within the bounds and given to
// `onChange` (`null` for an empty field). The caller owns `value` and sets it back. With `keep`,
// the text typed and not yet committed is kept.

import { Show, createEffect, createSignal, createUniqueId, on, splitProps, untrack } from "solid-js";
import { autoFocusField } from "./autoFocus";
import { FieldNote, noteAttrs, type Notes } from "./FieldNote";
import { fieldLabel } from "./fieldLabel";
import { FIELD_BARE, FIELD_BOX } from "./fieldLook";
import { numberText, parseNumber } from "./formModel";
import { classes, type Native } from "./native";
import { keptRead } from "../../state/kept";
import { useKept } from "./useKept";

export interface NumberFieldProps extends Notes, Omit<Native<HTMLInputElement>, "onInput" | "onKeyDown" | "ref"> {
  label: string;
  labelHidden?: boolean;
  value: number | null;
  min?: number;
  max?: number;
  step?: number;
  placeholder?: string;
  /** Drawn after the number (`px`). */
  unit?: string;
  disabled?: boolean;
  autoFocus?: boolean;
  focusRoot?: () => Element | undefined;
  onChange?: (value: number | null) => void;
  ref?: (el: HTMLInputElement) => void;
  /** The owner's name (useKept.ts): the text typed and not yet committed is kept under it. */
  keep?: string;
}

export function NumberField(props: NumberFieldProps) {
  const [own, rest] = splitProps(props, ["label", "labelHidden", "value", "min", "max", "step", "placeholder", "unit", "disabled", "autoFocus", "focusRoot", "hint", "error", "onChange", "ref", "keep", "class"]);
  const id = createUniqueId();
  // Typed and not committed: kept under `keep`, found again when drawn anew.
  const [draft, setDraft] = useKept<string | null>(() => own.keep, "draft", null, keptRead.text(200), { continuous: true });
  // The value when the field is made is where its text starts (a kept draft first); later values come by the effect below.
  const [text, setShown] = createSignal(untrack(() => draft() ?? numberText(own.value)));
  const setText = (t: string, typed = false) => {
    setShown(t);
    setDraft(typed ? t : null);
  };
  const bounds = () => ({ min: own.min, max: own.max });
  /**
   * The number last given to `onChange`, until the person types or the value changes: Enter then
   * leaving the field, or a step then leaving it, give it once (a view's value comes back later,
   * by a round trip, so `own.value` alone does not tell).
   */
  let sent: number | null | undefined;
  // The view's value wins when it changes (it clamped, or reset the form).
  createEffect(on(() => own.value, (v) => {
    sent = undefined;
    if (parseNumber(text(), bounds()) !== v) setText(numberText(v));
  }, { defer: true }));
  const commit = (raw: string) => {
    const n = parseNumber(raw, bounds());
    setText(numberText(n));
    if (n === own.value || n === sent) return;
    sent = n;
    own.onChange?.(n);
  };
  const step = (dir: 1 | -1) => {
    const now = parseNumber(text(), bounds()) ?? own.min ?? 0;
    const next = parseNumber(String(Number((now + dir * (own.step ?? 1)).toPrecision(12))), bounds());
    if (next !== null) commit(String(next));
  };
  const name = () => fieldLabel(own.label, own.labelHidden);
  return (
    <div class={classes("ui-number-field flex min-inline-0 flex-col gap-[0.2rem]", own.class)}>
      <Show when={name().above}>{(l) => <span class="ui-field-label text-xs text-muted">{l()}</span>}</Show>
      <span class={FIELD_BOX} data-disabled={own.disabled === true ? "true" : undefined}>
        <input
          {...rest}
          ref={(el) => {
            if (own.autoFocus === true) autoFocusField(el, own.focusRoot);
            own.ref?.(el);
          }}
          type="text"
          inputmode="decimal"
          class={FIELD_BARE}
          aria-label={name().name ?? own.label}
          placeholder={own.placeholder}
          value={text()}
          disabled={own.disabled ?? false}
          {...noteAttrs(`${id}-note`, own)}
          onInput={(e) => {
            sent = undefined;
            setText(e.currentTarget.value, true);
          }}
          // Leaving the field commits (the native `change` would only repeat it), and so does Enter.
          onBlur={(e) => { commit(e.currentTarget.value); }}
          onKeyDown={(e) => {
            if (e.isComposing) return;
            if (e.key === "Enter") commit(e.currentTarget.value);
            else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
              e.preventDefault();
              step(e.key === "ArrowUp" ? 1 : -1);
            }
          }}
        />
        <Show when={own.unit}>{(u) => <span class="ui-number-unit flex-none text-xs text-muted">{u()}</span>}</Show>
      </span>
      <FieldNote id={`${id}-note`} hint={own.hint} error={own.error} />
    </div>
  );
}
