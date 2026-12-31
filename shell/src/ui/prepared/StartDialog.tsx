// The Start dialog (wiki: Prepared conversations › Screens › 2, 2b): a prepared conversation that
// asks for inputs, or reads the machine's variables, is started from this modal, outside any
// conversation. Left, one control per input and the env names (a missing one with a field for a
// value for this start only); right, the message as the core renders it, its values marked by
// source, the error with its line when the template fails, and a warning naming the env values
// that go to the model. Start sends exactly the preview; Test start (from the editor) sends nothing.

import type { PresetInput } from "@bindings/PresetInput";
import { For, Match, Show, Switch } from "solid-js";
import { closeStartDialog, startDeps, startRequest } from "../../state/preparedDialog";
import { pds } from "../../state/preparedDialogStrings";
import { createStartForm, type StartForm, type StartRequest } from "../../state/preparedForm";
import { inputLabel } from "../../state/preparedInputs";
import { setupSummary } from "../../state/preparedMenu";
import { pst } from "../../state/preparedSettingsStrings";
import { navigate, settingsHref } from "../../state/router";
import type { SourceKind } from "../../state/preparedSources";
import { Badge, Button, Dialog, DialogFooter, Panel, Select, SwitchControl, TextArea, TextField } from "../lib";

/** The badge tone of each source: the machine's blue, the person's green, Papote's grey. */
const SOURCE_TONE = { env: "primary", input: "success", papote: undefined } as const;

/** The control of one input, by its type. */
function InputControl(props: { input: PresetInput; form: StartForm; onSubmit: () => void }) {
  const name = () => props.input.name;
  const text = () => {
    const v = props.form.values()[name()];
    return typeof v === "string" ? v : "";
  };
  const label = () => inputLabel(props.input);
  const required = () => props.input.required === true;
  return (
    <Switch>
      <Match when={props.input.type === "bool"}>
        <SwitchControl label={label()} checked={props.form.values()[name()] === true} data-input={name()} onChange={(on) => { props.form.setValue(name(), on); }} />
      </Match>
      <Match when={props.input.type === "multi"}>
        <TextArea label={label()} rows={4} value={text()} required={required()} data-input={name()} onInput={(v) => { props.form.setValue(name(), v); }} />
      </Match>
      <Match when={props.input.type === "list"}>
        <TextArea label={pds("list.label", { label: label() })} rows={3} value={text()} required={required()} data-input={name()} onInput={(v) => { props.form.setValue(name(), v); }} />
      </Match>
      <Match when={props.input.type === "choice"}>
        <Select
          label={label()}
          value={text()}
          options={[...(required() ? [] : [{ value: "", label: pds("choice.none") }]), ...(props.input.choices ?? []).map((c) => ({ value: c, label: c }))]}
          data-input={name()}
          onChange={(v) => { props.form.setValue(name(), v); }}
        />
      </Match>
      <Match when={true}>
        <TextField label={label()} value={text()} required={required()} data-input={name()} onInput={(v) => { props.form.setValue(name(), v); }} onSubmit={props.onSubmit} />
      </Match>
    </Switch>
  );
}

/** The rendered message, each value marked by its source. */
function Preview(props: { form: StartForm }) {
  const failed = () => {
    const r = props.form.result();
    return r?.status === "failed" ? r : null;
  };
  return (
    <div class="flex flex-col gap-2" data-part="preview">
      <p class="m-0 text-xs text-muted">{pds("preview.head")}</p>
      <Panel label={pds("preview.label")}>
        <div class="whitespace-pre-wrap break-words p-3 text-sm" aria-busy={props.form.pending()}>
          <Switch>
            <Match when={props.form.error()}>{(m) => <span class="text-bad-text">{pds("error.socket", { message: m() })}</span>}</Match>
            <Match when={props.form.empty().length > 0}><span class="text-muted">{pds("preview.empty")}</span></Match>
            <Match when={failed()}>
              {(f) => (
                <span class="text-bad-text" data-part="render-error">
                  <b>{pds("error.title")}</b>{" "}
                  {f().line === undefined ? f().message : pds("error.line", { line: f().line ?? 0, message: f().message })}
                </span>
              )}
            </Match>
            <Match when={props.form.segments()}>
              {(segments) => (
                <For each={segments()}>
                  {(s) => (s.kind === null ? <span>{s.text}</span> : <Badge tone={SOURCE_TONE[s.kind]} title={sourceTitle(s.kind)}>{s.text}</Badge>)}
                </For>
              )}
            </Match>
            <Match when={true}><span class="text-muted">{pds("preview.pending")}</span></Match>
          </Switch>
        </div>
      </Panel>
      <p class="m-0 text-xs text-muted">{pds("preview.legend")}</p>
    </div>
  );
}

function sourceTitle(kind: SourceKind): string {
  return pds(`source.${kind}`);
}

/** The env names the template uses: a missing one asks for a value for this start only (2b). */
function EnvPanels(props: { form: StartForm }) {
  return (
    <For each={props.form.env()}>
      {(row) => (
        <Show when={row.state !== "set"}>
          <Panel tone={row.state === "missing" ? "danger" : undefined} data-env={row.name} data-env-state={row.state}>
            <div class="flex flex-col gap-2 p-3">
              <Show when={row.state === "missing"} fallback={<p class="m-0 text-xs">{pds("env.oneoff.used", { name: row.name })}</p>}>
                <b class="text-sm">{pds("env.missing.title", { name: row.name })}</b>
                <p class="m-0 text-xs">{pds("env.missing.text")}</p>
              </Show>
              <TextField
                label={pds("env.oneoff")}
                value={props.form.oneOff()[row.name] ?? ""}
                autocomplete="off"
                data-env-value={row.name}
                onInput={(v) => { props.form.setOneOff(row.name, v); }}
              />
            </div>
          </Panel>
        </Show>
      )}
    </For>
  );
}

function StartBody(props: { request: StartRequest }) {
  const form = createStartForm(() => props.request, startDeps);
  const preset = () => props.request.preset;
  const model = () => setupSummary(preset().choice) || pds("send.model");
  const start = async () => {
    if (await form.start()) closeStartDialog();
  };
  const edit = () => {
    closeStartDialog();
    navigate(settingsHref("workspace/prepared-conversations", props.request.workspace));
  };
  return (
    <Dialog open title={preset().title} size="wide" data-dialog="prepared-start" onClose={() => { if (!form.starting()) closeStartDialog(); }}>
      <div class="flex flex-col gap-3" data-prepared-start={preset().id} data-test={props.request.test ? "" : undefined}>
        <Badge>{setupSummary(preset().choice) || pst("row.defaults")}</Badge>
        <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
          <div class="flex min-inline-0 flex-col gap-3">
            <p class="m-0 text-xs text-muted">{preset().inputs.length > 0 ? pds("fill") : pds("fill.none")}</p>
            <For each={preset().inputs}>{(input) => <InputControl input={input} form={form} onSubmit={() => { void start(); }} />}</For>
            <EnvPanels form={form} />
          </div>
          <div class="flex min-inline-0 flex-col gap-3">
            <Preview form={form} />
            <Panel tone="warning" data-part="send-warning">
              <div class="flex flex-col gap-1 p-3">
                <Show
                  when={form.sent().length > 0}
                  fallback={<b class="text-sm">{props.request.test ? pds("test") : pds("send.plain")}</b>}
                >
                  <b class="text-sm">{form.sent().length === 1 ? pds("send.one") : pds("send.many", { count: form.sent().length })}</b>
                  <p class="m-0 text-xs">{pds("send.text", { names: form.sent().join(", "), model: model() })}</p>
                  <Show when={props.request.test}><p class="m-0 text-xs">{pds("test")}</p></Show>
                </Show>
              </div>
            </Panel>
          </div>
        </div>
        <Show when={form.error() !== null && form.result() !== null}>
          <p class="m-0 text-xs text-bad-text" role="alert" data-part="start-error">{pds("start.failed", { message: form.error() ?? "" })}</p>
        </Show>
        <DialogFooter>
          <Button emphasis="low" data-action="edit-prepared" onPress={edit}>{pds("edit")}</Button>
          <span class="flex-1" />
          <Button emphasis="low" data-action="cancel-start" disabled={form.starting()} onPress={closeStartDialog}>{props.request.test ? pds("close") : pds("cancel")}</Button>
          <Show when={!props.request.test}>
            <Button tone="primary" disabled={!form.canStart()} data-action="start-prepared" onPress={() => { void start(); }}>
              {form.starting() ? pds("starting") : pds("start")}
            </Button>
          </Show>
        </DialogFooter>
      </div>
    </Dialog>
  );
}

/** Mounted once in the app: shows the dialog while `startRequest()` holds one. */
export function StartDialog() {
  return <Show when={startRequest()} keyed>{(request) => <StartBody request={request} />}</Show>;
}
