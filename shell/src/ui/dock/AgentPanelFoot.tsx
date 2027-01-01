// The agent chip panel's foot, always in view under its lists (mockup: pame/Proposal 6): Effort,
// "Auto (High)" first, which clears the effort so the model runs at its own level; then Approval (an
// open conversation's only) beside the notes: what a running turn keeps until the next
// (state/nextTurn.ts), that a change rereads the conversation at full price, and the quiet link to
// the workspace's defaults in Settings › Agent defaults. A model that takes no effort greys Effort
// and says why. A choice that failed is said at its top, with Investigate.

import type { ApprovalMode } from "@bindings/ApprovalMode";
import type { ChoiceField } from "@bindings/ChoiceField";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ChoicePatch } from "@bindings/ChoicePatch";
import { Show, createEffect, on } from "solid-js";
import { effortChoices, effortOfChoice, effortValue, type PanelLayout } from "../../state/agentPanel";
import { levelChoices, levelLine, loadLevels } from "../../state/levels";
import { nextTurnNote } from "../../state/nextTurn";
import { DEFAULT_APPROVAL, approvalWords, modelOffered, takesEffort, type Pame } from "../../state/pame";
import { pm } from "../../state/pameStrings";
import { followLink, settingsHref } from "../../state/router";
import { InvestigateError } from "../InvestigateButton";
import { Segmented, Select } from "../lib";
import { cx } from "../lib/native";
import { FORM_ERROR } from "../look";
import * as P from "./agentPanelLook";

export function AgentPanelFoot(props: {
  id: string;
  layout: PanelLayout;
  options: ChoiceOptions;
  value: Pame;
  workspace: string | null;
  busy: boolean;
  hasMessages: boolean;
  nextTurn: readonly ChoiceField[];
  error: string | null;
  onChoose: (patch: ChoicePatch) => void;
  onLeave: () => void;
}) {
  const outside = () => props.workspace === null;
  const notes = () => (
    <div class={P.NOTES}>
      <Show when={nextTurnNote(props.nextTurn)}>{(note) => <p class={P.NOTE} role="status" data-pp="next-turn">{note()}</p>}</Show>
      <Show when={props.hasMessages}><p class={P.NOTE} data-pp="cache-note">{pm("cache.note")}</p></Show>
      <Show when={props.value.approvalMode !== undefined && outside()}><p class={P.NOTE} data-pp="approval-outside">{pm("approval.outside")}</p></Show>
      <p class={P.NOTE} data-pp="defaults">
        <Show when={props.workspace} fallback={pm("defaults.outside")}>
          {(ws) => (
            <a
              class={P.DEFAULTS}
              href={settingsHref("agents/agent-defaults", ws())}
              data-action="agent-defaults"
              onClick={(e) => { followLink(e, settingsHref("agents/agent-defaults", ws())); props.onLeave(); }}
            >
              {pm("defaults.link")}
            </a>
          )}
        </Show>
      </p>
    </div>
  );
  return (
    <div class={P.FOOT} data-pp="foot">
      <Show when={props.error}>
        {(m) => (
          <div class={P.ERROR}>
            <p class={cx(FORM_ERROR, "m-0")} role="alert" data-pp-error>{m()}</p>
            <InvestigateError surface="conversation-panel" area="Agent section" message={m()} />
          </div>
        )}
      </Show>
      <EffortRow id={props.id} options={props.options} value={props.value} busy={props.busy} onChoose={props.onChoose} />
      <Show when={props.value.approvalMode} fallback={notes()}>
        {(mode) => (
          <div class={props.layout === "wide" ? P.HALVES : P.STACK}>
            <ApprovalRow id={props.id} mode={mode()} workspace={props.workspace} busy={props.busy} onChoose={(approvalMode) => { props.onChoose({ approvalMode }); }} />
            {notes()}
          </div>
        )}
      </Show>
    </div>
  );
}

function EffortRow(props: { id: string; options: ChoiceOptions; value: Pame; busy: boolean; onChoose: (patch: ChoicePatch) => void }) {
  const off = () => !takesEffort(props.options, props.value);
  // A function, not a ternary in the prop: a press reads `value` outside any owner, where the
  // compiled ternary's memo would never be disposed.
  const pressed = () => (off() ? undefined : effortValue(props.value.effort));
  return (
    <>
      <div class={P.FOOT_ROW} data-pp="effort" data-off={off() ? "" : undefined}>
        <span class={off() ? P.FOOT_KEY_OFF : P.FOOT_KEY} id={`${props.id}-effort`}>{pm("panel.effort")}</span>
        <Segmented
          aria-labelledby={`${props.id}-effort`}
          aria-describedby={off() ? `${props.id}-effort-why` : undefined}
          class={off() ? P.EFFORT_OFF : P.EFFORT}
          data-pp-choices="effort"
          value={pressed()}
          options={effortChoices(props.options, props.value)}
          disabled={off() || props.busy}
          onChange={(choice) => {
            const effort = effortOfChoice(choice);
            if (effort !== undefined) props.onChoose({ effort });
          }}
        />
      </div>
      <Show when={off()}>
        <p class={cx(P.NOTE, "px-4")} id={`${props.id}-effort-why`} data-pp="effort-off">
          {modelOffered(props.options, props.value) ? pm("effort.noneModel") : pm("effort.goneModel")}
        </p>
      </Show>
    </>
  );
}

/** When Papote asks for a go-ahead: its approval level's rows decide (wiki: Permissions and approval levels). */
function ApprovalRow(props: { id: string; mode: ApprovalMode; workspace: string | null; busy: boolean; onChoose: (mode: ApprovalMode) => void }) {
  // The workspace's own levels (the template's outside any workspace).
  createEffect(on(() => props.workspace, (ws) => { void loadLevels(ws); }));
  // Papote's four, as edited, then the person's own; the mode stays listed while the levels load.
  const choices = () => {
    const listed = levelChoices().map((l) => ({ value: l.id, label: l.id === DEFAULT_APPROVAL ? `${l.name} (default)` : l.name }));
    return listed.some((l) => l.value === props.mode) ? listed : [{ value: props.mode, label: approvalWords(props.mode).label }, ...listed];
  };
  return (
    <div class={P.FOOT_ROW} data-pp="approval">
      <span class={P.FOOT_KEY} id={`${props.id}-approval`}>{pm("panel.approval")}</span>
      <Select
        class={P.APPROVAL}
        aria-labelledby={`${props.id}-approval`}
        aria-describedby={`${props.id}-approval-line`}
        title={levelLine(props.mode)}
        data-pp-choices="approval"
        value={props.mode}
        options={choices()}
        disabled={props.busy}
        onChange={(mode) => { if (mode !== props.mode && levelChoices().some((l) => l.id === mode)) props.onChoose(mode); }}
      />
      <p class="sr-only" id={`${props.id}-approval-line`} data-pp="approval-line">
        {levelLine(props.mode)} {pm("approval.applies")}
      </p>
    </div>
  );
}
