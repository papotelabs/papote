// The narrow agent chip panel's first step (mockup: pame/Proposal 6, drawing 3 a): three rows,
// Agent, Provider and Model, each showing what is chosen and opening its own step. Effort and
// Approval are set under them, in the foot (AgentPanelFoot.tsx).

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { JSX } from "solid-js";
import { agentsOf } from "../../state/choices";
import { agentLabel, modelOffered, providerDot, providerLabel, shownModel, type Pame } from "../../state/pame";
import { pm, type PameKey } from "../../state/pameStrings";
import { AgentAvatar } from "../brand/Avatar";
import { StepRow } from "../lib/StepRow";
import * as L from "./look";
import * as P from "./agentPanelLook";
import type { ListStep } from "./panelSteps";

function SummaryRow(props: { step: ListStep; value: string; lead?: JSX.Element; note?: string; onOpen: (step: ListStep) => void }) {
  return (
    <StepRow
      name={pm(`panel.${props.step}` satisfies PameKey)}
      value={props.value}
      lead={props.lead}
      note={props.note}
      label={pm(`panel.open.${props.step}` satisfies PameKey, { value: props.value })}
      data-pp-open={props.step}
      onPress={() => { props.onOpen(props.step); }}
    />
  );
}

export function AgentPanelSummary(props: {
  options: ChoiceOptions;
  value: Pame;
  workspace: string | null;
  onOpen: (step: ListStep) => void;
}) {
  return (
    <div class={P.SUMMARY} data-pp="summary">
      <SummaryRow
        step="agent"
        value={agentLabel(props.value.agent, agentsOf(props.workspace) ?? props.options.agents)}
        lead={<AgentAvatar name={props.value.agent} workspace={props.workspace} size={16} />}
        onOpen={props.onOpen}
      />
      <SummaryRow
        step="provider"
        value={providerLabel(props.options, props.value.provider)}
        lead={<span class={L.provDot(providerDot(props.value.provider))} />}
        onOpen={props.onOpen}
      />
      <SummaryRow
        step="model"
        value={shownModel(props.options, props.value)}
        note={modelOffered(props.options, props.value) ? undefined : pm("models.notOffered")}
        onOpen={props.onOpen}
      />
    </div>
  );
}
