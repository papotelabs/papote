// An agent's default in a workspace, the right column of its Settings › Agents row: four selects
// (provider, model, effort, each "Not set" falling through to the agent's file, then Papote's
// default; and approval, a new conversation's, "Not set" being "ask for shells") and Reset while one is set. A change is saved at once, as Appearance's theme; no Save
// button. Reset is `settings.setAgentDefault` with `default: null`.

import type { AgentDefault } from "@bindings/AgentDefault";
import type { AgentDefaultView } from "@bindings/AgentDefaultView";
import { Show, createSignal } from "solid-js";
import {
  parseApproval, parseEffort, providerOffered, resolvedTakesEffort, withApproval, withEffort, withModel, withProvider,
} from "../../state/agentDefaultEdit";
import { at } from "../../state/agentStrings";
import { choices, setAgentDefault } from "../../state/choices";
import { messageOf } from "../../state/client";
import { APPROVAL, APPROVAL_MODES, EFFORTS, modelOf, providerOf } from "../../state/pame";
import { Button, Select, type Choice } from "../lib";
import { AG_DEF, AG_DEF_NOTE, AG_ERR, AG_LBL, AG_RESET } from "./look";

/** Each select's first option: the next step decides. */
const notSet = (): Choice => ({ value: "", label: at("notSet") });
const effortChoices = (): Choice[] => [notSet(), ...EFFORTS.map((x) => ({ value: x, label: x === "max" ? at("max") : x }))];
const unavailable = (value: string): Choice => ({ value, label: at("unavailableValue", { value }) });
const approvalChoices = (): Choice[] => [
  { value: "", label: at("approval.notSet") },
  ...APPROVAL_MODES.map((m) => ({ value: m, label: APPROVAL[m].label })),
];

export function AgentDefaults(props: {
  row: AgentDefaultView;
  workspace: string;
  workspaceName: string;
  onSaved: (view: AgentDefaultView) => void;
}) {
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  /** Where focus goes once Reset, which then hides, has done its work. */
  let providerSelect: HTMLSelectElement | undefined;
  const options = () => choices.options;
  const current = () => props.row.default;
  const provider = () => current()?.provider ?? "";
  const model = () => current()?.model ?? "";
  const effort = () => current()?.effort ?? "";
  const approval = () => current()?.approvalMode ?? "";
  const models = () => providerOf(options(), provider())?.models ?? [];
  const takesEffort = () => resolvedTakesEffort(options(), props.row.resolved);
  const names = () => ({ agent: props.row.label, workspace: props.workspaceName });
  const providerChoices = (): Choice[] => [
    notSet(),
    ...(options()?.providers ?? []).map((p) => ({ value: p.id, label: p.label })),
    ...(provider() !== "" && !providerOffered(options(), provider()) ? [unavailable(provider())] : []),
  ];
  const modelChoices = (): Choice[] => [
    notSet(),
    ...models().map((m) => ({ value: m.id, label: m.label })),
    ...(model() !== "" && modelOf(options(), provider(), model()) === undefined ? [unavailable(model())] : []),
  ];

  const save = async (next: AgentDefault | null) => {
    if (busy()) return;
    setBusy(true);
    setError(null);
    try {
      props.onSaved(await setAgentDefault(props.workspace, props.row.name, next));
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setBusy(false);
    }
    // Reset hides itself, dropping focus to the page: it goes to the first select, enabled again only now.
    const lost = document.activeElement === null || document.activeElement === document.body;
    if (next === null && error() === null && lost) providerSelect?.focus();
  };

  return (
    <div class={AG_DEF} aria-busy={busy()}>
      <label class={AG_LBL}>
        <span>{at("provider")}</span>
        <Select
          ref={(el: HTMLSelectElement) => { providerSelect = el; }}
          data-default-field="provider"
          aria-label={at("provider.aria", names())}
          disabled={busy()}
          value={provider()}
          options={providerChoices()}
          onChange={(v) => { void save(withProvider(options(), current(), v === "" ? null : v)); }}
        />
      </label>
      <label class={AG_LBL}>
        <span>{at("model")}</span>
        <Select
          data-default-field="model"
          aria-label={at("model.aria", names())}
          title={provider() === "" ? at("model.noProvider") : at("model.notSet")}
          disabled={busy() || provider() === ""}
          value={model()}
          options={modelChoices()}
          onChange={(v) => { void save(withModel(current(), v === "" ? null : v)); }}
        />
      </label>
      <label class={AG_LBL}>
        <span>{at("effort")}</span>
        <Select
          data-default-field="effort"
          aria-label={at("effort.aria", names())}
          title={takesEffort() ? undefined : at("effort.none")}
          disabled={busy() || (!takesEffort() && effort() === "")}
          value={effort()}
          options={effortChoices()}
          onChange={(v) => { void save(withEffort(current(), parseEffort(v))); }}
        />
      </label>
      <label class={AG_LBL}>
        <span>{at("approval")}</span>
        <Select
          data-default-field="approval"
          aria-label={at("approval.aria", names())}
          title={at("approval.title")}
          disabled={busy()}
          value={approval()}
          options={approvalChoices()}
          onChange={(v) => { void save(withApproval(current(), parseApproval(v))); }}
        />
      </label>
      <Show when={current() !== null}>
        <Button
          emphasis="low"
          class={AG_RESET}
          data-action="reset-default"
          label={at("reset.aria", names())}
          disabled={busy()}
          onPress={() => { void save(null); }}
        >
          {at("reset")}
        </Button>
      </Show>
      <Show when={props.row.defaultUnavailable}>
        <output class={`block ${AG_DEF_NOTE}`} data-default-unavailable="">{at("defaultUnavailable")}</output>
      </Show>
      <Show when={error()}>{(m) => <p class={AG_ERR} role="alert" data-save-error="">{m()}</p>}</Show>
    </div>
  );
}
