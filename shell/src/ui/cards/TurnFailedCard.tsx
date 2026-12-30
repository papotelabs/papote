// The `turn-failed` card, titled by why the turn stopped. Reason `interrupted` (Papote restarted
// mid-turn): Resume / Stop. Other reasons: Try again (greyed through a `retryAfterSeconds`
// countdown; not on context-full or no-tier-mapped), Switch model (a picker over the agent chip's
// options) and Stop. Context-full leads with Stop and compact (state/compactAfterStop.ts): Stop
// first, since the core compacts only on the person's turn, then the compaction; the person sends
// their message again after. No-tier-mapped also links to Settings › Model tiers, authentication to Providers.

import type { Card } from "@bindings/Card";
import { cx } from "../lib/native";
import { Match, Show, Switch, createSignal } from "solid-js";
import { ACTIONS, CODE_BLOCK, LINE, REQ_BAD } from "./look";
import { AnswerError, CardTitle, Settled, createAnswer } from "./parts";
import { Button, Glyph, Listbox } from "../lib";
import { agentsOf, choices } from "../../state/choices";
import { knownConversation } from "../../state/client";
import { shownFailure } from "../../state/storedNames";
import { LONG_WAIT_SECONDS, formatDuration, formatReset, namedModel } from "../../state/outside";
import { providerDot, providerLabel } from "../../state/pame";
import { pt } from "../../state/providerStrings";
import { modelPicks, offered, parsePick, settledLine, tfs, turnFailedTitle } from "../../state/turnFailedStrings";
import { stopAndCompact } from "../../state/compactAfterStop";
import { provDot, TOOL_LINK } from "../dock/look";
import { followLink, settingsHref } from "../../state/router";
import { createTicker } from "./ticker";
import { useNextAgentName } from "./askerContext";
import { cw } from "./cardWords";
import { InvestigateButton } from "../InvestigateButton";
import { conversationRef, type ErrorContext } from "../../state/investigate";

type TurnFailedRecord = Extract<Card, { kind: "turn-failed" }>;

/** Settings › Agents & models › Model tiers, where a tier is mapped to a model. */
const tiersHref = () => `${settingsHref("agents/model-tiers")}#tiers`;

/**
 * "Claude Code asks to wait 4 hr 12 min (until 18:30)": a subscription's limit can be hours away,
 * so a long wait names its clock time; a short one its length alone.
 */
function waitLine(provider: string, seconds: number, shownAt: number): string {
  const values = { provider: providerLabel(choices.options, provider), duration: formatDuration(seconds) };
  if (seconds < LONG_WAIT_SECONDS) return pt("wait", values);
  return pt("wait.until", { ...values, when: formatReset((shownAt + seconds * 1000) / 1000) });
}

/** What Investigate tells of a failed turn: the provider's message, its reason, provider and model. */
function turnFailedContext(card: TurnFailedRecord): ErrorContext {
  const d = card.data;
  const details: Record<string, string> = { Provider: d.provider, Model: d.model, "Card kind": card.kind };
  if (d.retryAfterSeconds !== undefined) details["Try again after (s)"] = String(d.retryAfterSeconds);
  return {
    surface: "turn-failed",
    message: d.message === "" ? turnFailedTitle(d.reason) : d.message,
    conversation: conversationRef(card.conversationId),
    code: d.reason,
    details,
    at: card.createdAt,
  };
}

export function TurnFailedCard(props: { card: TurnFailedRecord }) {
  const line = () => settledLine(props.card, choices.options);
  return (
    <Show when={line()} fallback={<Pending card={props.card} />}>
      {(l) => <Settled tone={l().tone}>{l().text}</Settled>}
    </Show>
  );
}

function Pending(props: { card: TurnFailedRecord }) {
  const answer = createAnswer(() => props.card);
  // Who is told of the cut-off step when the turn resumes: the agent that goes on, not who ran it.
  const next = useNextAgentName();
  const data = () => props.card.data;
  const shown = () => offered(data().reason);
  const [picking, setPicking] = createSignal(false);

  // The provider's wait, counted down from when the card was shown; no wait, no timer.
  const until = () => {
    const wait = data().retryAfterSeconds;
    return wait === undefined ? 0 : props.card.createdAt + wait * 1000;
  };
  const now = createTicker((t) => until() > t);
  const left = () => Math.max(0, Math.ceil((until() - now()) / 1000));

  // Stop and compact: busy from the press until the compaction has started (or was given up).
  const [compacting, setCompacting] = createSignal(false);
  const stopAndCompactNow = () => {
    if (answer.busy() || compacting()) return;
    setCompacting(true);
    const stop = async () => {
      await answer.send({ kind: "turn-failed", choice: "stop" });
      return answer.error() === null;
    };
    void stopAndCompact(props.card.conversationId, stop).finally(() => setCompacting(false));
  };

  return (
    <fieldset class={cx(REQ_BAD, "min-inline-0")} aria-label={turnFailedTitle(data().reason)}>
      <CardTitle icon={<Glyph name="triangle-alert" />} kind="turn-failed">
        {turnFailedTitle(data().reason)}
      </CardTitle>
      <div class="flex items-center gap-2 text-xs" data-turn-failed="model">
        <span class={provDot(providerDot(data().provider))} aria-hidden="true" />
        {providerLabel(choices.options, data().provider)} · {namedModel(choices.options, data().provider, data().model)}
      </div>
      <Switch>
        <Match when={shown().resume}>
          <p class={LINE}>{cw("turnFailed.interrupted", { agent: next() })}</p>
          <div class={ACTIONS}>
            <Button
              tone="primary"
              disabled={answer.busy()}
              data-action="resume"
              onPress={() => void answer.send({ kind: "turn-failed", choice: "resume" })}
            >
              Resume
            </Button>
            <Stop answer={answer} />
            <InvestigateButton context={() => turnFailedContext(props.card)} />
          </div>
        </Match>
        <Match when={true}>
          <Show when={data().message}>
            <div class={CODE_BLOCK}>{shownFailure(data(), agentsOf(knownConversation(props.card.conversationId)?.workspace ?? null), choices.options)}</div>
          </Show>
          <Show when={left() > 0}>
            <div class="flex flex-wrap items-center gap-x-2 text-xs text-bad-text" role="timer" data-wait>
              <span>{waitLine(data().provider, data().retryAfterSeconds ?? 0, props.card.createdAt)}</span>
              <b>{pt("wait.left", { duration: formatDuration(left()) })}</b>
            </div>
          </Show>
          <Show when={data().reason === "no-tier-mapped"}>
            <p class={LINE} data-no-tier="">
              {tfs("providers.hint")}{" "}
              <a class={TOOL_LINK} href={tiersHref()} data-link="tiers" onClick={(e) => { followLink(e, tiersHref()); }}>
                {tfs("tiers.link")}
              </a>
            </p>
          </Show>
          <Show when={data().reason === "authentication"}>
            <p class={LINE} data-authentication="">
              {tfs("providers.authHint")}{" "}
              <a class={TOOL_LINK} href={settingsHref("agents/providers")} data-link="providers" onClick={(e) => { followLink(e, settingsHref("agents/providers")); }}>
                {tfs("providers.link")}
              </a>
            </p>
          </Show>
          <Show when={shown().compact}>
            <p class={LINE} data-compact-hint="">{tfs("compact.hint")}</p>
          </Show>
          <div class={ACTIONS}>
            <Show when={shown().compact}>
              <Button
                tone="primary"
                disabled={answer.busy() || compacting()}
                title={tfs("compact.title")}
                data-action="stop-and-compact"
                onPress={stopAndCompactNow}
              >
                {tfs("compact")}
              </Button>
            </Show>
            <Show when={shown().retry}>
              <Button
                tone="primary"
                disabled={answer.busy() || left() > 0}
                data-action="retry"
                onPress={() => void answer.send({ kind: "turn-failed", choice: "retry" })}
              >
                {tfs("retry")}
              </Button>
            </Show>
            <Show when={shown().switchModel}>
              <Button
                tone={shown().retry || shown().compact ? undefined : "primary"}
                disabled={answer.busy()}
                data-action="switch-model"
                aria-expanded={picking()}
                onPress={() => setPicking(!picking())}
              >
                {tfs("switch")}
              </Button>
            </Show>
            <Stop answer={answer} />
            <InvestigateButton context={() => turnFailedContext(props.card)} />
          </div>
          <Show when={picking()}>
            <ModelPicker
              busy={answer.busy()}
              onPick={(pick) => void answer.send({ kind: "turn-failed", choice: "switch-model", ...pick })}
            />
          </Show>
        </Match>
      </Switch>
      <AnswerError error={answer.error()} />
    </fieldset>
  );
}

function Stop(props: { answer: ReturnType<typeof createAnswer> }) {
  return (
    <Button
      emphasis="low"
      disabled={props.answer.busy()}
      data-action="stop"
      onPress={() => void props.answer.send({ kind: "turn-failed", choice: "stop" })}
    >
      Stop
    </Button>
  );
}

/** The models the agent chip offers (the same options list); choosing one sends the switch. */
function ModelPicker(props: { busy: boolean; onPick: (pick: { provider: string; model: string }) => void }) {
  const picks = () => modelPicks(choices.options);
  return (
    <Show
      when={picks().length > 0}
      fallback={<output class={cx(LINE, "block")}>{choices.status === "loading" ? tfs("switch.loading") : tfs("switch.none")}</output>}
    >
      <Listbox
        label={tfs("switch.label")}
        data-turn-failed="models"
        options={picks()}
        disabled={props.busy}
        onChange={(v) => {
          const pick = parsePick(v);
          if (pick) props.onPick(pick);
        }}
      />
    </Show>
  );
}
