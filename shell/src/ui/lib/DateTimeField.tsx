// `ui-date-field` and `ui-time-field`: the system's own date or time input, which shows the value in
// the person's locale and opens its picker, framed as a text field (label above, hint or error
// below). The value in and out is plain text: `YYYY-MM-DD` or `HH:MM` (24-hour), `""` for none.
// `onChange` comes when the input commits a whole value or is emptied; the caller owns `value`.

import { Show, createUniqueId, splitProps } from "solid-js";
import { isDateValue, isTimeValue } from "@papote/plugin";
import { FieldNote, noteAttrs, type Notes } from "./FieldNote";
import { fieldLabel } from "./fieldLabel";
import { FIELD_BARE, FIELD_BOX } from "./fieldLook";
import { classes, type Native } from "./native";

export type DateTimeKind = "date" | "time";

export interface DateTimeFieldProps extends Notes, Omit<Native<HTMLInputElement>, "ref"> {
  kind: DateTimeKind;
  label: string;
  labelHidden?: boolean;
  value: string;
  min?: string;
  max?: string;
  disabled?: boolean;
  onChange?: (value: string) => void;
  ref?: (el: HTMLInputElement) => void;
}

/** `value` when it is a whole day (`date`) or time of day (`time`), else `""`; a time's seconds are dropped. */
export function dateTimeValue(kind: DateTimeKind, value: unknown): string {
  if (kind === "date") return isDateValue(value) ? value : "";
  if (typeof value !== "string") return "";
  const short = /^\d{2}:\d{2}:\d{2}(\.\d+)?$/.test(value) ? value.slice(0, 5) : value;
  return isTimeValue(short) ? short : "";
}

export function DateTimeField(props: DateTimeFieldProps) {
  const [own, rest] = splitProps(props, ["kind", "label", "labelHidden", "value", "min", "max", "disabled", "hint", "error", "onChange", "ref", "class"]);
  const id = createUniqueId();
  const name = () => fieldLabel(own.label, own.labelHidden);
  const bound = (v: string | undefined) => dateTimeValue(own.kind, v) || undefined;
  return (
    <div class={classes(`ui-${own.kind}-field flex min-inline-0 flex-col gap-[0.2rem]`, own.class)}>
      <Show when={name().above}>{(l) => <label for={id} class="ui-field-label text-xs text-muted">{l()}</label>}</Show>
      <span class={FIELD_BOX} data-disabled={own.disabled === true ? "true" : undefined}>
        <input
          {...rest}
          id={id}
          ref={(el) => { own.ref?.(el); }}
          type={own.kind}
          // To the minute: the value never carries seconds.
          step={own.kind === "time" ? 60 : undefined}
          class={FIELD_BARE}
          aria-label={name().name}
          value={dateTimeValue(own.kind, own.value)}
          min={bound(own.min)}
          max={bound(own.max)}
          disabled={own.disabled ?? false}
          {...noteAttrs(`${id}-note`, own)}
          // The native `change` fires once a whole value is in (or the field is emptied), not per key.
          onChange={(e) => {
            const v = dateTimeValue(own.kind, e.currentTarget.value);
            if (v !== dateTimeValue(own.kind, own.value)) own.onChange?.(v);
          }}
        />
      </span>
      <FieldNote id={`${id}-note`} hint={own.hint} error={own.error} />
    </div>
  );
}
