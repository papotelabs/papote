// An agent's default in a workspace, the right column of its Settings › Agents row: four selects
// (provider, model, effort, each "Not set" falling through to the agent's file, then Papote's
// default; and approval, a new conversation's, "Not set" following the workspace's general default,
// then Only most important) and Reset while one is set. A change is saved at once, as Appearance's
// theme; no Save button. Reset is `settings.setAgentDefault` with `default: null`.

import type { AgentDefault } from "@bindings/AgentDefault";
import type { AgentDefaultView } from "@bindings/AgentDefaultView";
import type { ApprovalMode } from "@bindings/ApprovalMode";
import type { Effort } from "@bindings/Effort";
import type { GeneralAgentDefaultView } from "@bindings/GeneralAgentDefaultView";
import { Show, createEffect, createSignal, on } from "solid-js";
import {
  generalAsDefault, generalInheritedEffort, inheritedEffort, parseApproval, parseEffort, providerOffered, resolvedTakesEffort,
  withApproval, withEffort, withModel, withProvider,
} from "../../state/agentDefaultEdit";
import { InvestigateError } from "../InvestigateButton";
import { capitalised } from "../../state/agentEntries";
import { at } from "../../state/agentStrings";
import { choices, setAgentDefault, setGeneralAgentDefault } from "../../state/choices";
import { messageOf } from "../../state/client";
import { levelChoices, levelName, loadLevels } from "../../state/levels";
import { DEFAULT_APPROVAL, EFFORTS, modelOf, providerOf } from "../../state/pame";
import { Button, Glyph, Select, type Choice } from "../lib";
import { AG_DEF, AG_DEF_NOTE, AG_ERR, AG_LBL, AG_RESET } from "./look";

/** Each select's first option: the next step decides. */
const notSet = (): Choice => ({ value: "", label: at("notSet") });
/** "Not set" names the level it then runs at, capitalised as the options beside it: "Not set (High)", as the chip's panel says it (pame.ts `effortNotSetLabel`). */
const effortChoices = (inherited: Effort | null): Choice[] => [
  { value: "", label: inherited === null ? at("notSet") : at("effort.notSet", { effort: capitalised(inherited) }) },
  ...EFFORTS.map((x) => ({ value: x, label: x === "max" ? at("max") : capitalised(x) })),
];
const unavailable = (value: string): Choice => ({ value, label: at("unavailableValue", { value }) });
/** "Not set" names the level it then follows: the general default's for an agent, Papote's for the general default. */
const approvalChoices = (scope: "agent" | "general", inherited: ApprovalMode): Choice[] => [
  { value: "", label: at(scope === "general" ? "general.approval.notSet" : "approval.notSet", { level: levelName(inherited) }) },
  ...levelChoices().map((l) => ({ value: l.id, label: l.name })),
];

export function AgentDefaults(props: {
  row: AgentDefaultView;
  workspace: string;
  workspaceName: string;
  /** The level a new conversation gets when this agent sets none: the general default's. */
  inheritedApproval: ApprovalMode;
  /** The effort the next steps give when this default sets none: the agent file's, else the general default's. */
  fallbackEffort: Effort | null;
  onSaved: (view: AgentDefaultView) => void;
}) {
  const save = async (next: AgentDefault | null): Promise<void> => {
    props.onSaved(await setAgentDefault(props.workspace, props.row.name, next));
  };
  return (
    <DefaultFields
      scope="agent"
      workspace={props.workspace}
      inheritedApproval={props.inheritedApproval}
      inheritedEffort={inheritedEffort(choices.options, props.row.resolved, props.row.default, props.fallbackEffort)}
      value={props.row.default}
      takesEffort={resolvedTakesEffort(choices.options, props.row.resolved)}
      unavailable={props.row.defaultUnavailable}
      names={{ agent: props.row.label, workspace: props.workspaceName }}
      save={save}
    />
  );
}

/** The workspace's general default: the same four selects over `settings.setGeneralAgentDefault`. */
export function GeneralDefault(props: {
  view: GeneralAgentDefaultView | null;
  workspace: string;
  workspaceName: string;
  onSaved: (view: GeneralAgentDefaultView) => void;
}) {
  const value = () => generalAsDefault(props.view);
  // No agent resolves it alone: effort is open unless the chosen model is known to take none.
  const takesEffort = () => {
    const v = value();
    if (v?.provider === undefined || v.model === undefined) return true;
    return modelOf(choices.options, v.provider, v.model)?.takesEffort ?? true;
  };
  const save = async (next: AgentDefault | null): Promise<void> => {
    props.onSaved(await setGeneralAgentDefault(props.workspace, next));
  };
  return (
    <DefaultFields
      scope="general"
      workspace={props.workspace}
      inheritedApproval={DEFAULT_APPROVAL}
      inheritedEffort={generalInheritedEffort(choices.options, value())}
      value={value()}
      takesEffort={takesEffort()}
      unavailable={props.view?.unavailable ?? false}
      names={{ agent: "", workspace: props.workspaceName }}
      save={save}
    />
  );
}

function DefaultFields(props: {
  scope: "agent" | "general";
  /** Whose levels the approval select lists. */
  workspace: string;
  inheritedApproval: ApprovalMode;
  /** The level "Not set" then runs at, named in its label; null: not known. */
  inheritedEffort: Effort | null;
  value: AgentDefault | null;
  takesEffort: boolean;
  unavailable: boolean;
  names: { agent: string; workspace: string };
  save: (next: AgentDefault | null) => Promise<void>;
}) {
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  // The approval select lists the workspace's levels: Papote's four, then the person's own.
  createEffect(on(() => props.workspace, (ws) => { void loadLevels(ws); }));
  /** Where focus goes once Reset, which then hides, has done its work. */
  let providerSelect: HTMLSelectElement | undefined;
  const options = () => choices.options;
  const current = () => props.value;
  const provider = () => current()?.provider ?? "";
  const model = () => current()?.model ?? "";
  const effort = () => current()?.effort ?? "";
  const approval = () => current()?.approvalMode ?? "";
  const models = () => providerOf(options(), provider())?.models ?? [];
  const takesEffort = () => props.takesEffort;
  const names = () => props.names;
  const aria = (key: "provider" | "model" | "effort" | "approval" | "reset") =>
    props.scope === "general" ? at(`general.${key}.aria`, names()) : at(`${key}.aria`, names());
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
      await props.save(next);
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
          aria-label={aria("provider")}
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
          aria-label={aria("model")}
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
          aria-label={aria("effort")}
          title={takesEffort() ? undefined : at("effort.none")}
          disabled={busy() || (!takesEffort() && effort() === "")}
          value={effort()}
          options={effortChoices(props.inheritedEffort)}
          onChange={(v) => { void save(withEffort(current(), parseEffort(v))); }}
        />
      </label>
      <label class={AG_LBL}>
        <span>{at("approval")}</span>
        <Select
          data-default-field="approval"
          aria-label={aria("approval")}
          title={at("approval.title")}
          disabled={busy()}
          value={approval()}
          options={approvalChoices(props.scope, props.inheritedApproval)}
          onChange={(v) => { void save(withApproval(current(), parseApproval(v))); }}
        />
      </label>
      <Show when={current() !== null}>
        <Button
          emphasis="low"
          class={AG_RESET}
          data-action="reset-default"
          label={aria("reset")}
          disabled={busy()}
          onPress={() => { void save(null); }}
        >
          {at("reset")}
        </Button>
      </Show>
      <Show when={props.unavailable}>
        <output class={`block ${AG_DEF_NOTE}`} data-default-unavailable="">
          <Glyph name="triangle-alert" /> {props.scope === "general" ? at("general.unavailable") : at("defaultUnavailable")}
        </output>
      </Show>
      <Show when={error()}>{(m) => <><p class={AG_ERR} role="alert" data-save-error="">{m()}</p><InvestigateError surface="settings" area="Agents: defaults" message={m()} /></>}</Show>
    </div>
  );
}
