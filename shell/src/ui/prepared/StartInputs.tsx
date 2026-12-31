// The Start dialog's left column (mockups 2 and 2b): one control per input by its type (text: a
// field; multi-line and list: a text area; choice: a select; yes/no: a switch; file: a path field
// with Browse…; conversation: a searchable picker, StartRefInputs.tsx), each at its default, a
// required one marked; then, per env variable the machine lacks, its one-off value field. Enter in
// a field and Ctrl+Enter in a text area start; Enter in a text area makes a new line, and in the
// conversation picker chooses.

import type { PresetInput } from "@bindings/PresetInput";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { For, Match, Show, Switch, createMemo, type Accessor } from "solid-js";
import type { TopicState } from "../../api/topics";
import { workspaceReadOf, type WorkspaceRead } from "../../state/preparedRefs";
import { Panel, Select, SwitchControl, TextArea, TextField, type FileBrowser } from "../lib";
import * as S from "./startLook";
import { labelOf, type StartModel } from "./startModel";
import { ConversationInput, FileInput } from "./StartRefInputs";
import { sdt } from "./startStrings";

/** Where the `file` and `conversation` inputs read the workspace: its topic, a retry of it, the file browser. */
export interface RefDeps {
  /** The workspace's snapshot while the caller lives; `null` subscribes to nothing. */
  workspace: (slug: Accessor<string | null>) => Accessor<TopicState<WorkspaceSnapshot>>;
  /** Asks the workspace's snapshot again after a failed read. */
  retry: (slug: string) => void;
  browser: () => FileBrowser;
}

/** Whether an input names something of the workspace, and so needs its snapshot. */
const namesWorkspace = (input: PresetInput) => input.type === "file" || input.type === "conversation";

/** The label a control shows: a list says it takes one item per line; a required one says so. */
function shownLabel(input: PresetInput): string {
  const base = input.type === "list" ? sdt.t("list.label", { label: labelOf(input) }) : labelOf(input);
  return input.required === true && input.type !== "bool" ? sdt.t("required", { label: base }) : base;
}

interface ControlProps {
  input: PresetInput;
  model: StartModel;
  read: Accessor<WorkspaceRead>;
  browser: Accessor<FileBrowser>;
  onRetry: () => void;
  onStart: () => void;
}

function Control(props: ControlProps) {
  const name = () => props.input.name;
  const text = () => {
    const v = props.model.values[name()];
    return typeof v === "string" ? v : "";
  };
  const set = (value: string | boolean) => { props.model.setValue(name(), value); };
  const fileOrConversation = (kind: "file" | "conversation") => {
    const Of = kind === "file" ? FileInput : ConversationInput;
    return (
      <Of
        input={props.input}
        label={shownLabel(props.input)}
        model={props.model}
        read={props.read()}
        browser={props.browser()}
        onRetry={props.onRetry}
        onStart={props.onStart}
      />
    );
  };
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
      <Match when={props.input.type === "file"}>{fileOrConversation("file")}</Match>
      <Match when={props.input.type === "conversation"}>{fileOrConversation("conversation")}</Match>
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

export function StartInputs(props: { model: StartModel; refs: RefDeps; onStart: () => void }) {
  const line = () => {
    const r = props.model.shown()?.result;
    return r?.status === "failed" ? r.line : undefined;
  };
  // The workspace's snapshot only when an input names something of it; read for the dialog's own
  // workspace, so a snapshot of another one never feeds its pickers.
  const slug = () => (props.model.inputs.some(namesWorkspace) ? props.model.workspace : null);
  // eslint-disable-next-line solid/reactivity -- the deps are the dialog's, fixed while it lives
  const topic = props.refs.workspace(slug);
  const read = createMemo(() => workspaceReadOf(topic(), props.model.workspace));
  const browser = createMemo(() => props.refs.browser());
  const retry = () => { props.refs.retry(props.model.workspace); };
  return (
    <div class={S.COLUMN} data-part="start-inputs">
      <p class={S.NOTE}>{props.model.inputs.length > 0 ? sdt.t("intro") : sdt.t("intro.none")}</p>
      <For each={props.model.inputs}>
        {(input) => <Control input={input} model={props.model} read={read} browser={browser} onRetry={retry} onStart={props.onStart} />}
      </For>
      <Show when={props.model.missingEnv().length > 0}>
        <For each={props.model.missingEnv()}>{(name) => <MissingEnv name={name} line={line()} model={props.model} onStart={props.onStart} />}</For>
      </Show>
    </div>
  );
}
