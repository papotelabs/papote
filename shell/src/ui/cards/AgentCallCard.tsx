// The `agent-call` card (`papote.call_agent`, mode `nested`): one line, as the notification card
// draws its own: the called agent, the task's first line, the run's state, its cost and duration.
// The state, cost and duration are read live from the nested run's turn (`turns[data.run]`); once
// the card carries its saved outcome, that is the state. The button folds the run's messages away
// from the conversation, or shows them again. The card waits for nobody: no status, no buttons
// that answer, never "needs you".

import type { Card } from "@bindings/Card";
import type { Turn } from "@bindings/Turn";
import { cx } from "../lib/native";
import { Show, createMemo } from "solid-js";
import { agentsOf } from "../../state/choices";
import { knownConversation } from "../../state/client";
import { conversationParam } from "../../state/router";
import { acs, agentCallFigures, agentCallState, firstLine, isFolded, isLive, toggleFold } from "../../state/agentCall";
import { agentLabel } from "../../state/pame";
import { KLINE, KLINE_TITLE, LINE_MUTED } from "./look";
import { EXPLAIN_IN_LINE, ExplainHere } from "../ExplainButton";
import { Button, Glyph } from "../lib";
import { BADGE_CORE } from "../look";
import { createTicker } from "./ticker";
import { cardBadge } from "./cardWords";

type AgentCallRecord = Extract<Card, { kind: "agent-call" }>;

export function AgentCallCard(props: { card: AgentCallRecord; turns: Record<string, Turn | undefined> }) {
  const data = () => props.card.data;
  const turn = () => props.turns[data().run];
  const state = createMemo(() => agentCallState(props.card.outcome, turn()));

  // A run in progress counts its duration up; an ended one keeps no timer.
  const now = createTicker(() => isLive(state()));
  const figures = () => agentCallFigures(turn(), now());

  const folded = () => isFolded(data().run);
  const agent = () => agentLabel(data().agent, agentsOf(knownConversation(conversationParam() ?? "")?.workspace ?? null));
  const task = () => firstLine(data().task);

  return (
    <div class="flex flex-col gap-1" data-agent-call-state={state()}>
      <fieldset class={cx(KLINE, "m-0 min-inline-0")} aria-label={`${acs("called")} ${agent()}: ${task()}`}>
        <Glyph name="bell" />
        <span class={KLINE_TITLE}>{acs("called")} {agent()}</span>
        <span class="min-w-0 truncate text-muted" title={data().task}>{task()}</span>
        <span class="flex-1" />
        <span class={LINE_MUTED} data-agent-call-line="state">{acs(`state_${state()}`)}</span>
        <Show when={figures()}>
          {(f) => <span class={LINE_MUTED} data-agent-call-line="figures">{f().cost} · {f().duration}</span>}
        </Show>
        <Button
          size="small"
          emphasis="low"
          aria-expanded={!folded()}
          data-action="toggle-run"
          onPress={() => { toggleFold(data().run); }}
        >
          <Glyph name={folded() ? "chevron-right" : "chevron-down"} />
          {folded() ? acs("show") : acs("hide")}
        </Button>
        <span class={BADGE_CORE}>{cardBadge("agent-call")}</span>
        <ExplainHere class={EXPLAIN_IN_LINE} />
      </fieldset>
      <Show when={folded()}><p class={LINE_MUTED}>{acs("folded")}</p></Show>
    </div>
  );
}
