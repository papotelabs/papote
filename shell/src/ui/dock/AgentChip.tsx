// The agent chip: a conversation's agent, provider, model and effort as one chip on the header's
// second line, opening one panel below it (wiki: Agent protocol, The agent chip; mockups:
// pame/forms.html variant b, dev/dev-editor.html #pame-fix). The open conversation, the
// New-conversation form and Home's prompt use it; `onChoose` is what a change does in each. A
// right-click on the chip or its panel offers Copy name (dockMenus.ts).

import type { ChoiceField } from "@bindings/ChoiceField";
import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { Conversation } from "@bindings/Conversation";
import type { PlanUsage } from "@bindings/PlanUsage";
import { Show, createEffect, createSignal, on } from "solid-js";
import { agentsOf, choices, loadWorkspaceAgents } from "../../state/choices";
import { mergeNextTurn, nextTurnOf, turnRunning } from "../../state/nextTurn";
import { agentLabel, chipApproval, chipEffort, chipTitle, effortLabel, providerDot, providerLabel, shownModel, type Pame } from "../../state/pame";
import { AgentAvatar } from "../brand/Avatar";
import { Chip, Popover } from "../lib";
import { AgentPanel } from "./AgentPanel";
import { demoNotice, ranLine } from "../../state/outside";
import type { FitPart } from "../../state/headFit";
import { useHeadFit } from "./headFit";
import { pt } from "../../state/providerStrings";
import { loadProviderRows } from "../../state/providerRows";
import * as L from "./look";
import { agentMenu } from "./dockMenuDecls";

export function AgentChip(props: {
  value: Pame;
  /** The workspace the conversation lives (or will live) in; null outside any: the Assistant only. */
  workspace: string | null;
  /** The panel's id, unique on the page. */
  panelId: string;
  /** Leave out the agent's avatar: the start form's header shows it already, beside the chip. */
  noAvatar?: boolean;
  /** An open conversation that has messages: a change makes the next model call reread it in full, in a running turn too. */
  hasMessages?: boolean;
  /** The open conversation: its panel gets the Tools entry, and the note on what a running turn keeps. */
  conversation?: Conversation;
  /**
   * The plan's usage, shown in the panel, for a conversation on an outside agent (null: none
   * reported yet); left out where it does not apply.
   */
  plan?: PlanUsage | null;
  /**
   * Applies a change; a throw is shown in the panel. An open conversation's answers the fields its
   * running turn keeps until the next (`chooseFor`); elsewhere it answers nothing.
   */
  onChoose: (patch: ChoicePatch) => Promise<unknown>;
}) {
  const [open, setOpen] = createSignal(false);
  const [chip, setChip] = createSignal<HTMLElement>();
  const options = () => choices.options;
  // The fields the running turn keeps until the next, gathered from each change made while it runs.
  const [waiting, setWaiting] = createSignal<readonly ChoiceField[]>([]);
  const running = () => props.conversation !== undefined && turnRunning(props.conversation.state);
  createEffect(on(running, (now) => { if (!now) setWaiting([]); }));
  const choose = async (patch: ChoicePatch): Promise<void> => {
    const kept = nextTurnOf(await props.onChoose(patch));
    if (running()) setWaiting((before) => mergeNextTurn(before, kept));
  };
  // The workspace's agent files are offered too: listed when the chip is shown there, and again
  // each time its panel opens, so a file added since is there.
  createEffect(on([() => props.workspace, open], ([workspace, isOpen], before) => {
    if (workspace === null) return;
    if (before === undefined || before[0] !== workspace || isOpen) loadWorkspaceAgents(workspace);
  }));
  // The providers that are not set up are listed in the panel too: read on show and on each open.
  createEffect(on(open, () => { loadProviderRows(); }));
  const agentName = () => agentLabel(props.value.agent, agentsOf(props.workspace));
  const effort = () => chipEffort(options(), props.value);
  const demo = () => demoNotice(options(), props.value.provider) !== null;
  const provider = () => providerLabel(options(), props.value.provider);
  const model = () => shownModel(options(), props.value);
  // The approval mode, only when it is not the default (wiki: The agent chip, Approval).
  const approval = () => chipApproval(props.value);
  const approvalSuffix = () => {
    const mode = approval();
    return mode ? ` · ${mode}` : "";
  };
  // In the conversation's status line, the parts that do not fit leave whole (headFit.tsx): drawn
  // for screen readers only, so the chip's name stays whole; its tooltip names them all.
  const fit = useHeadFit();
  const part = (name: FitPart, look: string) => (fit(name) ? look : "sr-only");
  const cut = (name: FitPart) => (fit(name) ? "" : undefined);
  /** The model an outside agent ran, on a second line of the tooltip (the header's strip that said it is gone). */
  const ran = () => (props.conversation ? ranLine(options(), props.conversation) : null);
  const title = () => {
    const first = `Agent, provider, model and effort: ${chipTitle(options(), props.value, agentsOf(props.workspace))} (${props.value.model})${approvalSuffix()}`;
    const r = ran();
    return r === null ? first : `${first}\n${r}`;
  };
  return (
    <span class={L.PK} ref={(el) => { agentMenu(el, () => props.value.agent, () => props.workspace); }}>
      <Chip
        ref={setChip}
        caret
        aria-controls={props.panelId}
        title={title()}
        data-action="agent-chip"
        onPress={() => setOpen(!open())}
      >
        <Show when={!props.noAvatar}><AgentAvatar name={props.value.agent} workspace={props.workspace} size={16} /></Show>
        <span class={part("agent", L.PK_AGENT)} data-chip="agent" data-fit-cut={cut("agent")}>{agentName()}</span>
        <span class={part("model", L.PK_SEP)} aria-hidden="true">·</span>
        <span class={part("model", L.provDot(providerDot(props.value.provider)))} aria-hidden="true" />
        {/* The demo's name is written beside its dot; another provider's is for screen readers. */}
        <Show when={demo()} fallback={<span class="sr-only">{provider()}</span>}>
          <span class={part("model", L.PK_DEMO)} data-chip="demo" data-fit-cut={cut("model")}>{pt("demo.chip")}</span>
        </Show>
        {/* The demo's one model bears its name: written once. */}
        <Show when={!demo() || model() !== provider()}>
          <span class={part("model", L.PK_MODEL)} data-chip="model" data-model-id={props.value.model} data-fit-cut={cut("model")}>{model()}</span>
        </Show>
        <Show when={effort()}>
          {(e) => (
            <>
              <span class={part("effort", L.PK_SEP)} aria-hidden="true">·</span>
              <span class={part("effort", L.PK_EFFORT)} data-chip="effort">{effortLabel(e())}</span>
            </>
          )}
        </Show>
        <Show when={approval()}>
          {(a) => (
            <span class={part("approval", L.PK_APPROVAL)}>
              <span class={L.PK_SEP} aria-hidden="true">·</span>
              <span class={L.PK_APPROVAL_TEXT} data-chip="approval">{a()}</span>
            </span>
          )}
        </Show>
      </Chip>
      <Popover open={open()} anchor={chip()} placement="bottom-start" fit label="Agent, provider, model and effort" id={props.panelId} onClose={() => setOpen(false)}>
        <AgentPanel
          id={props.panelId}
          value={props.value}
          workspace={props.workspace}
          hasMessages={props.hasMessages ?? false}
          conversation={props.conversation}
          plan={props.plan}
          nextTurn={running() ? waiting() : []}
          onChoose={choose}
          onLeave={() => setOpen(false)}
        />
      </Popover>
    </span>
  );
}
