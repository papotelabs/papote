// The Start dialog's left column (mockups 2 and 2b): one control per input by its type (text: a
// field; multi-line and list: a text area; choice: a select; yes/no: a switch), each at its default,
// a required one marked; then, per env variable the machine lacks, its one-off value field. Enter in
// a field and Ctrl+Enter in a text area start; Enter in a text area makes a new line.

import type { PresetInput } from "@bindings/PresetInput";
import { For, Match, Show, Switch } from "solid-js";
import { Panel, Select, SwitchControl, TextArea, TextField } from "../lib";
import * as S from "./startLook";
import { labelOf, type StartModel } from "./startModel";
import { sdt } from "./startStrings";

/** The label a control shows: a list says it takes one item per line; a required one says so. */
function shownLabel(input: PresetInput): string {
  const base = input.type === "list" ? sdt.t("list.label", { label: labelOf(input) }) : labelOf(input);
  return input.required === true && input.type !== "bool" ? sdt.t("required", { label: base }) : base;
}

function Control(props: { input: PresetInput; model: StartModel; onStart: () => void }) {
  const name = () => props.input.name;
  const text = () => {
    const v = props.model.values[name()];
    return typeof v === "string" ? v : "";
  };
  const set = (value: string | boolean) => { props.model.setValue(name(), value); };
  return (
    <Switch>
      <Match when={props.input.type === "bool"}>
        <SwitchControl label={labelOf(props.input)} checked={props.model.values[name()] === true} data-input={name()} onChange={set} />
      </Match>
      <Match when={props.input.type === "choice"}>
        <Select
          label={shownLabel(props.input)}
          value={text()}
          placeholder={sdt.t("choose")}
          options={(props.input.choices ?? []).map((c) => ({ value: c, label: c }))}
          aria-required={props.input.required === true}
          data-input={name()}
          onChange={set}
        />
      </Match>
      <Match when={props.input.type === "multi" || props.input.type === "list"}>
        <TextArea
          label={shownLabel(props.input)}
          value={text()}
          rows={3}
          aria-required={props.input.required === true}
          data-input={name()}
          onInput={set}
          onSubmit={() => { props.onStart(); }}
        />
      </Match>
      <Match when={true}>
        <TextField
          label={shownLabel(props.input)}
          value={text()}
          aria-required={props.input.required === true}
          data-input={name()}
          onInput={set}
          onSubmit={() => { props.onStart(); }}
        />
      </Match>
    </Switch>
  );
}

/** A missing env variable: what is wrong, a value for this start only (never stored), and the other ways. */
function MissingEnv(props: { name: string; line: number | undefined; model: StartModel; onStart: () => void }) {
  return (
    <Panel tone="danger" data-part="env-missing" data-env={props.name}>
      <p class="m-0 text-sm font-semibold">{sdt.t("env.missing", { name: props.name })}</p>
      <p class="m-0 text-xs">
        {props.line === undefined ? sdt.t("env.missingNoLine", { name: props.name }) : sdt.t("env.missingAt", { name: props.name, line: props.line })}
      </p>
      <TextField
        label={sdt.t("env.once")}
        value={props.model.env[props.name] ?? ""}
        autocomplete="off"
        spellcheck={false}
        data-env-once={props.name}
        onInput={(value) => { props.model.setEnv(props.name, value); }}
        onSubmit={() => { props.onStart(); }}
      />
      <p class="m-0 text-xs text-muted">{sdt.t("env.hint", { name: props.name })}</p>
    </Panel>
  );
}

export function StartInputs(props: { model: StartModel; onStart: () => void }) {
  const line = () => {
    const r = props.model.shown()?.result;
    return r?.status === "failed" ? r.line : undefined;
  };
  return (
    <div class={S.COLUMN} data-part="start-inputs">
      <p class={S.NOTE}>{props.model.inputs.length > 0 ? sdt.t("intro") : sdt.t("intro.none")}</p>
      <For each={props.model.inputs}>{(input) => <Control input={input} model={props.model} onStart={props.onStart} />}</For>
      <Show when={props.model.missingEnv().length > 0}>
        <For each={props.model.missingEnv()}>{(name) => <MissingEnv name={name} line={line()} model={props.model} onStart={props.onStart} />}</For>
      </Show>
    </div>
  );
}
