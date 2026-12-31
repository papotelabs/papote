// One input variable's editor (wiki: Prepared conversations › Screens › 3, "Edit input.files"):
// its name, label, type, choices (a choice's), default by type (none for a conversation, which
// takes none), and Required (not for a yes/no, which is never empty); each fault under its field,
// checked live with the core's rules.

import type { InputKind } from "@bindings/InputKind";
import { Show } from "solid-js";
import { INPUT_KINDS, kindHint, kindLabel, linesOf, takesDefault, withKind, type InputErrors, type InputField, type InputForm } from "../../state/preparedInputs";
import { prf } from "../../state/preparedRefsStrings";
import { pst } from "../../state/preparedSettingsStrings";
import { Select, SwitchControl, TextArea, TextField } from "../lib";
import { PC_ERR, PC_FIELD, PC_INPUT_EDIT, PC_INPUT_PAIR, PC_NOTE } from "./preparedLook";

const isKind = (v: string): v is InputKind => (INPUT_KINDS as readonly string[]).includes(v);

export function PreparedInputEditor(props: {
  /** The editor's element id (the row's Edit button controls it). */
  id: string;
  input: InputForm;
  errors: InputErrors;
  disabled: boolean;
  onChange: (input: InputForm) => void;
}) {
  const fieldId = (field: string) => `${props.id}-${field}`;
  const errorId = (field: InputField) => `${props.id}-${field}-error`;
  const fault = (field: InputField) => ({
    "aria-invalid": props.errors[field] !== undefined,
    "aria-describedby": props.errors[field] !== undefined ? errorId(field) : undefined,
  });
  const error = (field: InputField) => (
    <Show when={props.errors[field]}>{(e) => <p class={PC_ERR} id={errorId(field)} data-input-error={field}>{e()}</p>}</Show>
  );
  const set = (patch: Partial<InputForm>) => { props.onChange({ ...props.input, ...patch }); };
  const choiceOptions = () => [
    { value: "", label: pst("input.default.choice.none") },
    ...linesOf(props.input.choices).map((c) => ({ value: c, label: c })),
  ];

  return (
    <div class={PC_INPUT_EDIT} id={props.id} role="group" aria-label={pst("input.edit", { name: props.input.name })} data-input-editor={props.input.key}>
      <div class={PC_INPUT_PAIR}>
        <div class={PC_FIELD}>
          <TextField id={fieldId("name")} label={pst("input.name")} value={props.input.name} disabled={props.disabled} {...fault("name")} data-input-field="name" onInput={(v) => { set({ name: v }); }} />
          {error("name")}
        </div>
        <div class={PC_FIELD}>
          <TextField label={pst("input.label")} placeholder={props.input.name} value={props.input.label} disabled={props.disabled} {...fault("label")} data-input-field="label" onInput={(v) => { set({ label: v }); }} />
          {error("label")}
        </div>
      </div>
      {/* A select, not a segmented control: the inputs column is too narrow for seven segments on one row. */}
      <Select
        label={pst("input.type")}
        value={props.input.type}
        options={INPUT_KINDS.map((k) => ({ value: k, label: kindLabel(k) }))}
        disabled={props.disabled}
        data-input-field="type"
        onChange={(v) => { if (isKind(v)) props.onChange(withKind(props.input, v)); }}
      />
      <p class={PC_NOTE}>{kindHint(props.input.type)}</p>
      <Show when={props.input.type === "choice"}>
        <div class={PC_FIELD}>
          <TextArea label={pst("input.choices")} rows={3} value={props.input.choices} disabled={props.disabled} {...fault("choices")} data-input-field="choices" onInput={(v) => { set({ choices: v }); }} />
          {error("choices")}
        </div>
      </Show>
      {/* A yes/no has no Required, a conversation no default: the one control left takes the whole width rather than half of it. A path needs that width too. */}
      <div class={props.input.type === "bool" || props.input.type === "file" || !takesDefault(props.input.type) ? PC_FIELD : PC_INPUT_PAIR} data-part="input-default">
        <Show when={takesDefault(props.input.type)}>
          <div class={PC_FIELD}>
            <DefaultField input={props.input} disabled={props.disabled} fault={fault("default")} choices={choiceOptions()} onChange={set} />
            {error("default")}
          </div>
        </Show>
        <Show when={props.input.type !== "bool"}>
          <SwitchControl label={pst("input.required")} checked={props.input.required} disabled={props.disabled} data-input-field="required" onChange={(on) => { set({ required: on }); }} />
        </Show>
      </div>
    </div>
  );
}

/** The default's control, by the input's type. */
function DefaultField(props: {
  input: InputForm;
  disabled: boolean;
  fault: { "aria-invalid": boolean; "aria-describedby": string | undefined };
  choices: { value: string; label: string }[];
  onChange: (patch: Partial<InputForm>) => void;
}) {
  const text = (v: string) => { props.onChange({ defaultText: v }); };
  return (
    <>
      <Show when={props.input.type === "text"}>
        <TextField label={pst("input.default")} value={props.input.defaultText} disabled={props.disabled} {...props.fault} data-input-field="default" onInput={text} />
      </Show>
      <Show when={props.input.type === "file"}>
        <TextField
          label={pst("input.default.file")}
          placeholder={prf.t("file.placeholder")}
          value={props.input.defaultText}
          disabled={props.disabled}
          spellcheck={false}
          autocomplete="off"
          class="font-mono"
          {...props.fault}
          data-input-field="default"
          onInput={text}
        />
      </Show>
      <Show when={props.input.type === "multi"}>
        <TextArea label={pst("input.default")} rows={3} value={props.input.defaultText} disabled={props.disabled} {...props.fault} data-input-field="default" onInput={text} />
      </Show>
      <Show when={props.input.type === "list"}>
        <TextArea label={pst("input.default.lines")} rows={3} value={props.input.defaultText} disabled={props.disabled} {...props.fault} data-input-field="default" onInput={text} />
      </Show>
      <Show when={props.input.type === "choice"}>
        <Select label={pst("input.default")} value={props.input.defaultText} options={props.choices} disabled={props.disabled} {...props.fault} data-input-field="default" onChange={text} />
      </Show>
      <Show when={props.input.type === "bool"}>
        <SwitchControl label={pst("input.default.bool")} checked={props.input.defaultFlag} disabled={props.disabled} data-input-field="default" onChange={(on) => { props.onChange({ defaultFlag: on }); }} />
      </Show>
    </>
  );
}
