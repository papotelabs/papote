// The editor's inputs (mockup 3): a table of the inputs the Start dialog asks for, and an edit form
// for the one being changed (name, label, type, choices, default, required). Each is `input.<name>`
// in the template. A fault of a name or of the choices is said under the table, from `inputErrors`.

import type { InputKind } from "@bindings/InputKind";
import type { PresetInput } from "@bindings/PresetInput";
import { For, Show, createSignal } from "solid-js";
import { inputLabel, listFromText } from "../../state/preparedInputs";
import { inputErrors } from "../../state/preparedSettings";
import { pst } from "../../state/preparedSettingsStrings";
import { Badge, Button, IconButton, Select, SwitchControl, Table, TableCell, TableRow, TextArea, TextField, type Choice } from "../lib";
import { PC_ERR, PC_NOTE } from "./preparedLook";

const KINDS: readonly InputKind[] = ["text", "multi", "choice", "bool", "list"];

const kindChoices = (): Choice[] => KINDS.map((k) => ({ value: k, label: pst(`type.${k}`) }));

/** `input` with `patch` laid over it; a patched field set to undefined is dropped. */
function patched(input: PresetInput, patch: { [K in keyof PresetInput]?: PresetInput[K] | undefined }): PresetInput {
  const merged: Record<string, unknown> = { ...input, ...patch };
  return Object.fromEntries(Object.entries(merged).filter(([, value]) => value !== undefined)) as unknown as PresetInput;
}

/** The first name `inputN` not taken. */
function freeName(inputs: readonly PresetInput[]): string {
  let n = inputs.length + 1;
  while (inputs.some((i) => i.name === `input${n}`)) n += 1;
  return `input${n}`;
}

function DefaultField(props: { input: PresetInput; disabled: boolean; onChange: (input: PresetInput) => void }) {
  const text = () => (typeof props.input.default === "string" ? props.input.default : Array.isArray(props.input.default) ? props.input.default.join("\n") : "");
  const set = (value: string) => {
    if (props.input.type === "list") props.onChange(patched(props.input, { default: value === "" ? undefined : listFromText(value) }));
    else props.onChange(patched(props.input, { default: value === "" ? undefined : value }));
  };
  return (
    <Show
      when={props.input.type !== "bool"}
      fallback={
        <SwitchControl label={pst("input.default.bool")} checked={props.input.default === true} disabled={props.disabled} data-input-field="default" onChange={(on) => { props.onChange(patched(props.input, { default: on ? true : undefined })); }} />
      }
    >
      <Show
        when={props.input.type === "choice"}
        fallback={
          <Show
            when={props.input.type === "text"}
            fallback={<TextArea label={pst("input.default")} rows={2} value={text()} disabled={props.disabled} data-input-field="default" onInput={set} />}
          >
            <TextField label={pst("input.default")} value={text()} disabled={props.disabled} data-input-field="default" onInput={set} />
          </Show>
        }
      >
        <Select
          label={pst("input.default")}
          value={text()}
          options={[{ value: "", label: "—" }, ...(props.input.choices ?? []).map((c) => ({ value: c, label: c }))]}
          disabled={props.disabled}
          data-input-field="default"
          onChange={set}
        />
      </Show>
    </Show>
  );
}

/** The form of one input. */
function InputForm(props: { input: PresetInput; disabled: boolean; onChange: (input: PresetInput) => void; onDone: () => void }) {
  const retype = (type: string) => {
    const kind = KINDS.find((k) => k === type);
    if (kind === undefined) return;
    props.onChange(patched(props.input, { type: kind, default: undefined, choices: kind === "choice" ? (props.input.choices ?? []) : undefined, required: kind === "bool" ? undefined : props.input.required }));
  };
  return (
    <div class="flex flex-col gap-3 rounded-sm border border-border bg-surface-2 p-3" data-part="input-form">
      <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <TextField label={pst("input.name")} value={props.input.name} disabled={props.disabled} autocomplete="off" data-input-field="name" onInput={(v) => { props.onChange(patched(props.input, { name: v })); }} />
        <TextField label={pst("input.label")} value={props.input.label ?? ""} disabled={props.disabled} autocomplete="off" data-input-field="label" onInput={(v) => { props.onChange(patched(props.input, { label: v === "" ? undefined : v })); }} />
        <Select label={pst("input.type")} value={props.input.type} options={kindChoices()} disabled={props.disabled} data-input-field="type" onChange={retype} />
        <Show when={props.input.type !== "bool"}>
          <div class="flex items-end">
            <SwitchControl label={pst("input.required")} checked={props.input.required === true} disabled={props.disabled} data-input-field="required" onChange={(on) => { props.onChange(patched(props.input, { required: on ? true : undefined })); }} />
          </div>
        </Show>
      </div>
      <Show when={props.input.type === "choice"}>
        <TextArea
          label={pst("input.choices")}
          rows={3}
          value={(props.input.choices ?? []).join("\n")}
          disabled={props.disabled}
          data-input-field="choices"
          onInput={(v) => { props.onChange(patched(props.input, { choices: listFromText(v) })); }}
        />
      </Show>
      <DefaultField input={props.input} disabled={props.disabled} onChange={props.onChange} />
      <div><Button emphasis="low" data-action="input-done" onPress={props.onDone}>{pst("input.done")}</Button></div>
    </div>
  );
}

export function PreparedInputs(props: { inputs: readonly PresetInput[]; disabled: boolean; onChange: (inputs: PresetInput[]) => void }) {
  const [editing, setEditing] = createSignal<number | null>(null);
  const errors = () => inputErrors(props.inputs);
  const replace = (index: number, input: PresetInput) => { props.onChange(props.inputs.map((old, i) => (i === index ? input : old))); };
  const add = () => {
    const at = props.inputs.length;
    props.onChange([...props.inputs, { name: freeName(props.inputs), type: "text" }]);
    setEditing(at);
  };
  const remove = (index: number) => {
    props.onChange(props.inputs.filter((_, i) => i !== index));
    setEditing(null);
  };
  return (
    <div class="flex flex-col gap-2" data-part="inputs">
      <Show when={props.inputs.length > 0} fallback={<p class={PC_NOTE}>{pst("inputs.empty")}</p>}>
        <Table
          label={pst("inputs.table")}
          columns={[
            { label: pst("inputs.col.name"), align: "start" },
            { label: pst("inputs.col.label"), align: "start" },
            { label: pst("inputs.col.type"), align: "start" },
            { label: pst("inputs.col.required"), align: "start" },
            { label: "", align: "end" },
          ]}
        >
          <For each={props.inputs}>
            {(input, i) => (
              <TableRow data-input-row={input.name}>
                <TableCell align="start"><code>{input.name}</code></TableCell>
                <TableCell align="start">{inputLabel(input)}</TableCell>
                <TableCell align="start">{pst(`type.${input.type}`)}</TableCell>
                <TableCell align="start">{input.required === true ? <Badge>{pst("inputs.required")}</Badge> : null}</TableCell>
                <TableCell align="end">
                  <IconButton icon="pencil" label={pst("inputs.edit", { name: input.name })} disabled={props.disabled} data-action="input-edit" onPress={() => { setEditing(editing() === i() ? null : i()); }} />
                  <IconButton icon="trash-2" label={pst("inputs.delete", { name: input.name })} disabled={props.disabled} data-action="input-delete" onPress={() => { remove(i()); }} />
                </TableCell>
              </TableRow>
            )}
          </For>
        </Table>
      </Show>
      {/* Not a `For` over the inputs: each keystroke replaces the input, which would remount its form and drop the focus. */}
      <Show when={props.inputs[editing() ?? -1]}>
        {(input) => <InputForm input={input()} disabled={props.disabled} onChange={(next) => { replace(editing() ?? -1, next); }} onDone={() => { setEditing(null); }} />}
      </Show>
      <For each={[...errors().values()]}>{(m) => <p class={PC_ERR} data-field-error="inputs">{m}</p>}</For>
      <div><Button icon="plus" disabled={props.disabled} data-action="input-add" onPress={add}>{pst("inputs.add")}</Button></div>
    </div>
  );
}
