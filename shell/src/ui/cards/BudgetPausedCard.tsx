// The `budget-paused` card. Slice 1 raises only `scope: "turn"` (the per-turn cap): Continue once /
// Stop. The monthly scopes (Raise budget, Switch model) show their fallback text until they land.

import type { Card } from "@bindings/Card";
import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { cx } from "../lib/native";
import { Match, Show, Switch } from "solid-js";
import { stepsCount } from "../../state/cardStrings";
import { formatCost } from "../../state/format";
import { capIsSet } from "../../state/settingsForm";
import { ACTIONS, LINE_MUTED, REQ } from "./look";
import { AnswerError, CardTitle, Settled, createAnswer } from "./parts";
import { cw } from "./cardWords";
import { Button, Glyph } from "../lib";

type BudgetPausedRecord = Extract<Card, { kind: "budget-paused" }>;

function amount(value: number, cap: "steps" | "cost" | undefined): string {
  if (cap === "cost") return formatCost(Math.round(value * 1_000_000));
  return stepsCount(value);
}

/**
 * Where the cap comes from, naming only the limits that cap (0 is no cap). Both at 0: the cap was
 * lifted after this turn paused.
 */
export function capSource(settings: Pick<WorkspaceSettings, "maxStepsPerTurn" | "maxCostPerTurn">): string {
  const limits: string[] = [];
  if (capIsSet(settings.maxStepsPerTurn)) limits.push(amount(settings.maxStepsPerTurn, "steps"));
  if (capIsSet(settings.maxCostPerTurn)) limits.push(formatCost(Math.round(settings.maxCostPerTurn * 1_000_000)));
  if (limits.length === 0) return "Settings › Workspace › Limits › Per-turn cap now sets no cap: this turn paused before it was lifted.";
  return `From Settings › Workspace › Limits › Per-turn cap: ${limits.join(" or ")} per turn, nested agents included.`;
}

export function BudgetPausedCard(props: { card: BudgetPausedRecord; settings: WorkspaceSettings | null }) {
  const data = () => props.card.data;
  const round = () => amount(data().limit, data().cap);
  const continued = () => {
    const o = props.card.outcome;
    return o !== null && "choice" in o && o.choice === "continued-once";
  };
  return (
    <Switch>
      <Match when={props.card.status === "pending"}>
        <Pending card={props.card} settings={props.settings} />
      </Match>
      <Match when={props.card.status === "expired"}>
        <Settled tone="no">{cw("budget.stopped")}</Settled>
      </Match>
      <Match when={continued()}>
        <Settled tone="ok">{cw("budget.continued", { round: round() })}</Settled>
      </Match>
      <Match when={true}>
        {/* Answered without an outcome this shell can read: its plain-text words. */}
        <Settled tone="no">{props.card.fallback}</Settled>
      </Match>
    </Switch>
  );
}

function Pending(props: { card: BudgetPausedRecord; settings: WorkspaceSettings | null }) {
  const answer = createAnswer(() => props.card);
  const data = () => props.card.data;
  // The mockup's per-turn variant: "Turn limit reached: 100 steps in this turn".
  const title = () =>
    data().scope === "turn" ? `Turn limit reached: ${amount(data().spent, data().cap)} in this turn` : props.card.fallback;
  return (
    <fieldset class={cx(REQ, "min-inline-0")} aria-label={title()}>
      <CardTitle icon={<Glyph name="coins" />} kind="budget-paused">
        <span>{title()}</span>
      </CardTitle>
      <div class="block-[6px] overflow-hidden rounded-[3px] bg-surface-2" aria-hidden="true">
        <i class="block block-full inline-full rounded-[3px] bg-pending-text" />
      </div>
      <Show
        when={data().scope === "turn"}
        fallback={<p class={LINE_MUTED}>This budget is answered from a later version of Papote.</p>}
      >
        <Show
          when={props.settings}
          fallback={<p class={LINE_MUTED}>Outside any workspace, the default per-turn cap applies, nested agents included.</p>}
        >
          {(settings) => <p class={LINE_MUTED} data-cap-source="">{capSource(settings())}</p>}
        </Show>
        <div class={ACTIONS}>
          <Button
            tone="primary"
            disabled={answer.busy()}
            data-action="continue-once"
            title={`Allows another ${amount(data().limit, data().cap)}, then pauses again`}
            onPress={() => void answer.send({ kind: "budget-paused", choice: "continue-once" })}
          >
            Continue once
          </Button>
          <Button
            emphasis="low"
            disabled={answer.busy()}
            data-action="stop"
            onPress={() => void answer.send({ kind: "budget-paused", choice: "stop" })}
          >
            Stop
          </Button>
        </div>
      </Show>
      <AnswerError error={answer.error()} />
    </fieldset>
  );
}
