// The agent chip's panel (wiki: Agent protocol, The agent chip; mockup: pame/Proposal 6). Wide:
// three columns, Agent | Provider | Model, each list scrolling on its own, over a foot that stays in
// view (Effort, Approval, the notes), wherever the window has room, from the dock too. Narrow (a
// small window): one step at a time, the summary first (panelSteps.ts). Every choice applies at once; a provider alone keeps
// the model if it offers it, else takes its default (state/pame.ts `applyPatch`, as the server
// does). Tools is not here: it is the conversation's ⋯ menu's "Tools…" (ToolsDialog.tsx). Disabled
// states live here: a model that takes no effort, the Assistant alone outside a workspace, a model
// its provider no longer offers (shown current but greyed). A right-click on it offers Copy name,
// as on the chip.

import type { ChoiceField } from "@bindings/ChoiceField";
import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { PlanUsage } from "@bindings/PlanUsage";
import { Match, Show, Switch, createEffect, createSignal } from "solid-js";
import type { PanelLayout } from "../../state/agentPanel";
import { agentsOf, choices, loadChoices } from "../../state/choices";
import { messageOf } from "../../state/client";
import { agentsHere, type Pame } from "../../state/pame";
import { pruneRecentAgents, recordRecentAgent } from "../../state/recentAgents";
import { InvestigateError } from "../InvestigateButton";
import { Button } from "../lib";
import { cx } from "../lib/native";
import { FORM_ERROR } from "../look";
import { AgentList } from "./AgentList";
import { ModelColumn, ProviderColumn } from "./AgentPanelColumns";
import { AgentPanelFoot } from "./AgentPanelFoot";
import { AgentPanelSummary } from "./AgentPanelSummary";
import * as P from "./agentPanelLook";
import { agentMenu } from "./dockMenuDecls";
import * as L from "./look";
import { createPanelSteps, type PanelSteps } from "./panelSteps";

export function AgentPanel(props: {
  id: string;
  value: Pame;
  workspace: string | null;
  hasMessages: boolean;
  /** The plan's usage on an outside agent (null: none reported yet); undefined where it does not apply. */
  plan?: PlanUsage | null;
  /** The fields a running turn keeps until the next (state/nextTurn.ts): a note names them; none when no turn runs. */
  nextTurn?: readonly ChoiceField[];
  /** Wide (three columns, the default) or narrow (steps), as the chip found the room (AgentChip.tsx). */
  layout?: PanelLayout;
  /** The narrow panel's steps, when the chip owns them (its Escape goes back one); else the panel's own. */
  steps?: PanelSteps;
  onChoose: (patch: ChoicePatch) => Promise<void>;
  /** The panel's link was followed: the chip closes. */
  onLeave: () => void;
}) {
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const layout = () => props.layout ?? "wide";
  const own = createPanelSteps();
  const steps = () => props.steps ?? own;
  const outside = () => props.workspace === null;
  const options = () => choices.options;
  /** Applies a change; answers whether it went through (a failure is said in the foot). */
  const choose = async (patch: ChoicePatch): Promise<boolean> => {
    if (busy()) return false;
    setBusy(true);
    setError(null);
    try {
      await props.onChoose(patch);
      if (patch.agent !== undefined) recordRecentAgent(props.workspace, patch.agent);
      return true;
    } catch (err) {
      setError(messageOf(err));
      return false;
    } finally {
      setBusy(false);
    }
  };
  // Recently used keeps only the agents this workspace still offers, once they are listed.
  createEffect(() => {
    const listed = agentsOf(props.workspace);
    if (listed !== undefined) pruneRecentAgents(props.workspace, listed.map((a) => a.name));
  });
  const agents = (opts: ChoiceOptions) => agentsHere(agentsOf(props.workspace) ?? opts.agents, outside());
  /** Narrow: a pick applies, then the panel goes back to the summary, or on to the models after a provider. */
  const pickThen = async (patch: ChoicePatch, changed: boolean, next: "back" | "model") => {
    const ok = changed ? await choose(patch) : true;
    if (ok && next === "model") steps().open("model");
    else steps().back();
  };
  const columns = (opts: ChoiceOptions) => (
    <div class={P.COLUMNS}>
      <AgentList
        layout="wide" id={props.id} value={props.value.agent} workspace={props.workspace} agents={agents(opts)} outside={outside()} disabled={busy()}
        onChange={(agent) => { if (agent !== props.value.agent) void choose({ agent }); }}
      />
      <div class={P.VLINE} aria-hidden="true" />
      <ProviderColumn
        layout="wide" id={props.id} options={opts} value={props.value} disabled={busy()} onLeave={props.onLeave}
        onChange={(provider) => { if (provider !== props.value.provider) void choose({ provider }); }}
      />
      <div class={P.VLINE} aria-hidden="true" />
      <ModelColumn layout="wide" id={props.id} options={opts} value={props.value} disabled={busy()} plan={props.plan} onChange={(model) => void choose({ model })} />
    </div>
  );
  const narrow = (opts: ChoiceOptions) => (
    <Switch fallback={<><AgentPanelSummary options={opts} value={props.value} workspace={props.workspace} onOpen={(s) => { steps().open(s); }} /><div class={P.SPACER} /></>}>
      <Match when={steps().step() === "agent"}>
        <AgentList
          layout="narrow" id={props.id} value={props.value.agent} workspace={props.workspace} agents={agents(opts)} outside={outside()} disabled={busy()}
          onBack={() => { steps().back(); }}
          onChange={(agent) => void pickThen({ agent }, agent !== props.value.agent, "back")}
        />
      </Match>
      <Match when={steps().step() === "provider"}>
        <ProviderColumn
          layout="narrow" id={props.id} options={opts} value={props.value} disabled={busy()} onLeave={props.onLeave}
          onBack={() => { steps().back(); }}
          onChange={(provider) => void pickThen({ provider }, provider !== props.value.provider, "model")}
        />
      </Match>
      <Match when={steps().step() === "model"}>
        <ModelColumn
          layout="narrow" id={props.id} options={opts} value={props.value} disabled={busy()} plan={props.plan}
          onBack={() => { steps().back(); }}
          onChange={(model) => void pickThen({ model }, true, "back")}
        />
      </Match>
    </Switch>
  );
  // The chip's Popover is the dialog (its name, id, focus and way out); this is its body.
  return (
    <div
      class={layout() === "wide" ? P.BODY_WIDE : P.BODY_NARROW}
      aria-busy={busy()}
      data-press-zone=""
      data-pp-layout={layout()}
      ref={(el) => { steps().setRoot(el); agentMenu(el, () => props.value.agent, () => props.workspace); }}
    >
      <Show when={choices.status !== "loading" || options() !== null} fallback={<output class={cx(L.PP_WHY, "block pbs-3 px-4")}>Loading the choices…</output>}>
        <Show when={options()} fallback={
          <div class="flex flex-col gap-2 p-4">
            <p class={cx(FORM_ERROR, "m-0")} role="alert">The choices could not be listed: {choices.error ?? "unknown error"}.</p>
            <InvestigateError class={L.PP_INVESTIGATE} surface="conversation-panel" area="Agent section: choices" message={`The choices could not be listed: ${choices.error ?? "unknown error"}.`} />
            <Button class="self-start" onPress={() => { loadChoices(); }}>Retry</Button>
          </div>
        }>
          {(opts) => (
            <>
              <Show when={layout() === "wide"} fallback={narrow(opts())}>{columns(opts())}</Show>
              <Show when={layout() === "wide" || steps().step() === "summary"}>
                <AgentPanelFoot
                  id={props.id}
                  layout={layout()}
                  options={opts()}
                  value={props.value}
                  workspace={props.workspace}
                  busy={busy()}
                  hasMessages={props.hasMessages}
                  nextTurn={props.nextTurn ?? []}
                  error={error()}
                  onChoose={(patch) => void choose(patch)}
                  onLeave={props.onLeave}
                />
              </Show>
            </>
          )}
        </Show>
      </Show>
    </div>
  );
}
