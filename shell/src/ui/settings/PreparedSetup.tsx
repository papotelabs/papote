// The editor's "Starts with" (wiki: Prepared conversations › Screens › 3): agent, provider, model
// and effort, each "Default" when not set, from the workspace's `ChoiceOptions`, a value the
// workspace lacks kept as "(not here)"; each select's error under it. And the line saying there is
// no approval level here: a preset never shows or sets one.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import { Show } from "solid-js";
import { EFFORTS, effortLabel, modelOf, providerOf } from "../../state/pame";
import type { FormField, PresetForm } from "../../state/preparedForm";
import { pst } from "../../state/preparedSettingsStrings";
import { Select, type Choice } from "../lib";
import { PC_ERR, PC_FIELD, PC_NOTE, PC_SETUP, PC_SETUP_CELL } from "./preparedLook";

type SetupField = "agent" | "provider" | "model" | "effort";

export function PreparedSetup(props: {
  form: PresetForm;
  options: ChoiceOptions | null;
  disabled: boolean;
  errorOf: (field: FormField) => string | undefined;
  errorId: (field: FormField) => string;
  onChange: (field: SetupField, value: string) => void;
}) {
  const unavailable = (value: string): Choice => ({ value, label: pst("edit.unavailable", { value }) });
  const notSet = (): Choice => ({ value: "", label: pst("edit.default") });
  const agentChoices = (): Choice[] => {
    const agents = props.options?.agents ?? [];
    const out = [notSet(), ...agents.map((a) => ({ value: a.name, label: a.label }))];
    if (props.form.agent !== "" && !agents.some((a) => a.name === props.form.agent)) out.push(unavailable(props.form.agent));
    return out;
  };
  const providerChoices = (): Choice[] => {
    const out = [notSet(), ...(props.options?.providers ?? []).map((p) => ({ value: p.id, label: p.label }))];
    if (props.form.provider !== "" && providerOf(props.options, props.form.provider) === undefined) out.push(unavailable(props.form.provider));
    return out;
  };
  const modelChoices = (): Choice[] => {
    const models = providerOf(props.options, props.form.provider)?.models ?? [];
    const out = [notSet(), ...models.map((m) => ({ value: m.id, label: m.label }))];
    if (props.form.model !== "" && modelOf(props.options, props.form.provider, props.form.model) === undefined) out.push(unavailable(props.form.model));
    return out;
  };
  const effortChoices = (): Choice[] => [notSet(), ...EFFORTS.map((e) => ({ value: e, label: effortLabel(e) }))];
  /** A select's error state: set on it, its line under it. */
  const faultOf = (field: FormField) => ({
    "aria-invalid": props.errorOf(field) !== undefined,
    "aria-describedby": props.errorOf(field) !== undefined ? props.errorId(field) : undefined,
  });
  const fieldError = (field: FormField) => (
    <Show when={props.errorOf(field)}>{(e) => <p class={PC_ERR} id={props.errorId(field)} data-field-error={field}>{e()}</p>}</Show>
  );

  return (
    <div class={PC_FIELD}>
      <div class={PC_SETUP}>
        <div class={PC_SETUP_CELL}>
          <Select label={pst("edit.agent")} value={props.form.agent} options={agentChoices()} disabled={props.disabled} {...faultOf("agent")} data-field="agent" onChange={(v) => { props.onChange("agent", v); }} />
          {fieldError("agent")}
        </div>
        <div class={PC_SETUP_CELL}>
          <Select label={pst("edit.provider")} value={props.form.provider} options={providerChoices()} disabled={props.disabled} {...faultOf("provider")} data-field="provider" onChange={(v) => { props.onChange("provider", v); }} />
          {fieldError("provider")}
        </div>
        <div class={PC_SETUP_CELL}>
          <Select
            label={pst("edit.model")}
            value={props.form.model}
            options={modelChoices()}
            title={props.form.provider === "" ? pst("edit.model.noProvider") : undefined}
            disabled={props.disabled || props.form.provider === ""}
            {...faultOf("model")}
            data-field="model"
            onChange={(v) => { props.onChange("model", v); }}
          />
          {fieldError("model")}
        </div>
        <Select label={pst("edit.effort")} value={props.form.effort} options={effortChoices()} disabled={props.disabled} data-field="effort" onChange={(v) => { props.onChange("effort", v); }} />
      </div>
      <p class={PC_NOTE} data-part="no-approval">{pst("edit.noApproval")}</p>
    </div>
  );
}
