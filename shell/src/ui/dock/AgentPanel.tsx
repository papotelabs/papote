// The agent chip's panel (wiki: Agent protocol, The agent chip): Agent, Provider, Model and
// Effort sections, the Approval entry and the Tools entry (an open conversation's: when Papote asks
// before a command, and the tools it has; not part of PAME, so not in the New-conversation form), the
// note on what a running turn keeps until the next (state/nextTurn.ts), then the link to the workspace's defaults
// in Settings › Agents. Disabled states
// live here: a model that takes no effort, the Assistant alone outside a workspace, a model its
// provider no longer offers (shown current but greyed). A right-click on it offers Copy name, as
// on the chip.

import type { ChoiceField } from "@bindings/ChoiceField";
import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { Conversation } from "@bindings/Conversation";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { PlanUsage } from "@bindings/PlanUsage";
import { Show, createEffect, createSignal, on } from "solid-js";
import { agentsOf, choices, loadChoices } from "../../state/choices";
import { messageOf } from "../../state/client";
import { levelChoices, levelLine, loadLevels } from "../../state/levels";
import { nextTurnNote } from "../../state/nextTurn";
import { pm } from "../../state/pameStrings";
import type { ApprovalMode } from "@bindings/ApprovalMode";
import {
  DEFAULT_APPROVAL,
  EFFORTS,
  agentsHere,
  effortLabel,
  effortNotSetLabel,
  modelDefaultEffort,
  modelOffered,
  providerDot,
  providerOf,
  takesEffort,
  type Pame,
} from "../../state/pame";
import { followLink, settingsHref } from "../../state/router";
import { AgentAvatar } from "../brand/Avatar";
import { Button, Listbox, Segmented, type Choice, type FullChoice } from "../lib";
import { cx } from "../lib/native";
import * as L from "./look";
import { FORM_ERROR } from "../look";
import { PlanLine, UnusableNotes } from "./ProviderNotes";
import { providerRows, unusableRows, whyUnusable } from "../../state/providerRows";
import { pt } from "../../state/providerStrings";
import { agentMenu } from "./dockMenuDecls";
import { AgentList } from "./AgentList";
import { ToolsSection } from "./ToolsSection";
import { InvestigateError } from "../InvestigateButton";

/** The hint under the Effort section's buttons. */
const MAX_HINT = "Max: the most work per answer, and the costliest.";
const EFFORT_CHOICES: Choice[] = EFFORTS.map((e) => ({ value: e, label: effortLabel(e), detail: e === "max" ? MAX_HINT : undefined }));

export function AgentPanel(props: {
  id: string;
  value: Pame;
  workspace: string | null;
  hasMessages: boolean;
  /** The open conversation, for its Tools entry under Approval; absent in the New-conversation form and on Home. */
  conversation?: Conversation;
  /** The plan's usage on an outside agent (null: none reported yet); undefined where it does not apply. */
  plan?: PlanUsage | null;
  /** The fields a running turn keeps until the next (state/nextTurn.ts): a note names them; none when no turn runs. */
  nextTurn?: readonly ChoiceField[];
  onChoose: (patch: ChoicePatch) => Promise<void>;
  /** The panel's link was followed: the chip closes. */
  onLeave: () => void;
}) {
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const outside = () => props.workspace === null;
  const options = () => choices.options;
  const choose = async (patch: ChoicePatch) => {
    if (busy()) return;
    setBusy(true);
    setError(null);
    try {
      await props.onChoose(patch);
    } catch (err) {
      setError(messageOf(err));
    } finally {
      setBusy(false);
    }
  };
  // The chip's Popover is the dialog (its name, id, focus and way out); this is its body.
  return (
    <div aria-busy={busy()} data-press-zone="" ref={(el) => { agentMenu(el, () => props.value.agent, () => props.workspace); }}>
      <Show when={choices.status !== "loading" || options() !== null} fallback={<output class={cx(L.PP_WHY, "block")}>Loading the choices…</output>}>
        <Show when={options()} fallback={
          <div class={L.PP_SEC}>
            <p class={cx(FORM_ERROR, L.PP_ERROR)} role="alert">The choices could not be listed: {choices.error ?? "unknown error"}.</p>
            <InvestigateError class={L.PP_INVESTIGATE} surface="conversation-panel" area="Agent section: choices" message={`The choices could not be listed: ${choices.error ?? "unknown error"}.`} />
            <Button class={L.PP_BUTTON} onPress={() => { loadChoices(); }}>Try again</Button>
          </div>
        }>
          {(opts) => (
            <>
              <div class={L.PP_SEC} data-pp="agent" data-off={outside() ? "" : undefined}>
                <span class={outside() ? L.PP_LABEL_OFF : L.POP_LABEL} id={`${props.id}-agent`}>Agent</span>
                <AgentList
                  labelledBy={`${props.id}-agent`}
                  value={props.value.agent}
                  options={agentsHere(agentsOf(props.workspace) ?? opts().agents, outside()).map((a) => ({ value: a.name, label: a.label }))}
                  disabled={outside() || busy()}
                  lead={(o) => <AgentAvatar name={o.value} workspace={props.workspace} size={16} />}
                  onChange={(agent) => { if (agent !== props.value.agent) void choose({ agent }); }}
                />
                <Show when={outside()}>
                  <p class={L.PP_WHY}>Outside a workspace, the Assistant is the only agent.</p>
                </Show>
              </div>
              <div class={L.PP_SEC_NEXT} data-pp="provider">
                <span class={L.POP_LABEL} id={`${props.id}-provider`}>Provider</span>
                <Segmented
                  aria-labelledby={`${props.id}-provider`}
                  class={L.PP_SEGMENTED}
                  data-pp-choices="provider"
                  value={props.value.provider}
                  options={[
                    ...opts().providers.map((p) => ({ value: p.id, label: p.label, detail: p.id })),
                    // Listed but not set up: shown greyed, never chosen; the notes below say why.
                    ...unusableRows(opts(), providerRows.view).map((r) => ({
                      value: r.id,
                      label: r.label,
                      detail: pt("unusable.option", { provider: r.label, why: whyUnusable(r) }),
                      disabled: true,
                    })),
                  ]}
                  disabled={busy()}
                  lead={(o) => <span class={L.provDot(providerDot(o.value))} aria-hidden="true" />}
                  onChange={(provider) => void choose({ provider })}
                />
                <UnusableNotes rows={unusableRows(opts(), providerRows.view)} onLeave={props.onLeave} />
                <Show when={props.plan !== undefined}>
                  <PlanLine plan={props.plan ?? null} />
                </Show>
              </div>
              <ModelSection id={props.id} options={opts()} value={props.value} busy={busy()} onChoose={(model) => void choose({ model })} />
              <EffortSection id={props.id} options={opts()} value={props.value} busy={busy()} onChoose={(effort) => void choose({ effort })} />
              <Show when={props.value.approvalMode}>
                {(mode) => (
                  <ApprovalSection
                    id={props.id}
                    mode={mode()}
                    workspace={props.workspace}
                    outside={outside()}
                    busy={busy()}
                    onChoose={(approvalMode) => void choose({ approvalMode })}
                  />
                )}
              </Show>
              <Show when={props.conversation}>{(c) => <ToolsSection id={props.id} conversation={c()} />}</Show>
            </>
          )}
        </Show>
      </Show>
      <Show when={error()}>{(m) => <><p class={cx(FORM_ERROR, L.PP_ERROR)} role="alert" data-pp-error>{m()}</p><InvestigateError class={L.PP_INVESTIGATE} surface="conversation-panel" area="Agent section" message={m()} /></>}</Show>
      <Show when={nextTurnNote(props.nextTurn ?? [])}>
        {(note) => <p class={L.PP_CACHE} role="status" data-pp="next-turn">{note()}</p>}
      </Show>
      <Show when={props.hasMessages}>
        <p class={L.PP_CACHE} data-pp="cache-note">{pm("cache.note")}</p>
      </Show>
      <div class={L.PP_FOOT} data-pp="defaults">
        <Show
          when={props.workspace}
          fallback={<p class={L.PP_FOOT_WHY}>Outside a workspace there are no workspace defaults: Papote's default applies.</p>}
        >
          {(ws) => (
            <a
              class={L.TOOL_LINK}
              href={settingsHref("agents/agent-defaults", ws())}
              data-action="agent-defaults"
              onClick={(e) => { followLink(e, settingsHref("agents/agent-defaults", ws())); props.onLeave(); }}
            >
              Defaults in Settings › Agent defaults
            </a>
          )}
        </Show>
      </div>
    </div>
  );
}

function ModelSection(props: { id: string; options: ChoiceOptions; value: Pame; busy: boolean; onChoose: (model: string) => void }) {
  const provider = () => providerOf(props.options, props.value.provider);
  const gone = () => !modelOffered(props.options, props.value);
  /** The provider's models; first, greyed, the current one when the provider no longer offers it. */
  const models = (): FullChoice[] => [
    ...(gone() ? [{ value: props.value.model, label: props.value.model, detail: "not offered", disabled: true }] : []),
    ...(provider()?.models ?? []).map((m) => ({ value: m.id, label: m.label, detail: m.takesEffort ? undefined : pm("chip.noEffort") })),
  ];
  return (
    <div class={L.PP_SEC_NEXT} data-pp="model">
      <span class={L.POP_LABEL} id={`${props.id}-model`}>Model</span>
      <Show when={provider() || gone()} fallback={<p class={L.PP_WHY}>This provider is no longer configured: choose another.</p>}>
        <Listbox
          aria-labelledby={`${props.id}-model`}
          data-pp-choices="model"
          value={props.value.model}
          options={models()}
          disabled={props.busy}
          onChange={(model) => { if (model !== props.value.model) props.onChoose(model); }}
        />
      </Show>
      <Show when={gone() && provider()}>
        <p class={L.PP_WHY}>The provider no longer offers this model: it keeps it until you choose another.</p>
      </Show>
    </div>
  );
}

function EffortSection(props: { id: string; options: ChoiceOptions; value: Pame; busy: boolean; onChoose: (effort: Pame["effort"]) => void }) {
  const noEffort = () => !takesEffort(props.options, props.value);
  // A function, not a ternary in the prop: a press reads `value` outside any owner, where the
  // compiled ternary's memo would never be disposed.
  const pressed = () => (noEffort() ? undefined : (props.value.effort ?? undefined));
  return (
    <div class={L.PP_SEC_NEXT} data-pp="effort" data-off={noEffort() ? "" : undefined}>
      <span class={noEffort() ? L.PP_LABEL_OFF : L.POP_LABEL} id={`${props.id}-effort`}>Effort</span>
      <Segmented
        aria-labelledby={`${props.id}-effort`}
        class={noEffort() ? L.PP_SEGMENTED_OFF : L.PP_SEGMENTED}
        data-pp-choices="effort"
        value={pressed()}
        options={EFFORT_CHOICES}
        disabled={noEffort() || props.busy}
        onChange={(effort) => { const e = EFFORTS.find((x) => x === effort); if (e !== undefined) props.onChoose(e); }}
      />
      <Show
        when={noEffort()}
        fallback={
          <>
            {/* None pressed: the level it then runs at, "Not set (High)", never "default". */}
            <Show when={props.value.effort === null ? modelDefaultEffort(props.options, props.value.provider, props.value.model) : null}>
              {(level) => <p class={L.PP_WHY} data-pp="effort-unset">{effortNotSetLabel(level())}</p>}
            </Show>
            <p class={L.PP_WHY} data-pp="max-hint">{MAX_HINT}</p>
          </>
        }
      >
        <p class={L.PP_WHY}>
          {modelOffered(props.options, props.value) ? pm("effort.noneModel") : "Not known for a model the provider no longer offers."}
        </p>
      </Show>
    </div>
  );
}

/** A list, as Model's: long labels in a segmented row wrapped onto a ragged second line. Papote's four, as edited, then the person's own. */
const approvalChoices = (): FullChoice[] =>
  levelChoices().map((l) => ({
    value: l.id,
    label: l.name,
    badge: l.id === DEFAULT_APPROVAL ? "default" : undefined,
  }));

/** When Papote asks for a go-ahead: its approval level's rows decide (wiki: Permissions and approval levels). */
function ApprovalSection(props: { id: string; mode: ApprovalMode; workspace: string | null; outside: boolean; busy: boolean; onChoose: (mode: ApprovalMode) => void }) {
  // The workspace's own levels (the template's outside any workspace).
  createEffect(on(() => props.workspace, (ws) => { void loadLevels(ws); }));
  return (
    <div class={L.PP_SEC_NEXT} data-pp="approval">
      <span class={L.POP_LABEL} id={`${props.id}-approval`}>Approval</span>
      <Listbox
        aria-labelledby={`${props.id}-approval`}
        aria-describedby={`${props.id}-approval-line`}
        data-pp-choices="approval"
        value={props.mode}
        options={approvalChoices()}
        disabled={props.busy}
        onChange={(mode) => { if (levelChoices().some((l) => l.id === mode)) props.onChoose(mode); }}
      />
      <p class={L.PP_WHY} id={`${props.id}-approval-line`} data-pp="approval-line">
        {levelLine(props.mode)} {pm("approval.applies")}
      </p>
      <Show when={props.outside}>
        <p class={L.PP_WHY}>Commands run only in a workspace: this applies once the conversation is moved into one.</p>
      </Show>
    </div>
  );
}
