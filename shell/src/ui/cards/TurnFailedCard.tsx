// The `turn-failed` card. Reason `interrupted` (Papote restarted mid-turn): Resume / Stop. Other
// reasons: Try again (greyed through a `retryAfterSeconds` countdown; not on context-full or
// no-tier-mapped), Switch model (a picker over the agent chip's options) and Stop. No-tier-mapped
// and authentication also link to Settings › Providers & models. Compact and retry waits for its backend method.

import type { Card } from "@bindings/Card";
import type { TurnFailedReason } from "@bindings/TurnFailedReason";
import { cx } from "../lib/native";
import { Match, Show, Switch, createSignal } from "solid-js";
import { ACTIONS, CODE_BLOCK, LINE, REQ_BAD } from "./look";
import { AnswerError, CardTitle, Settled, createAnswer } from "./parts";
import { Button, Glyph, Listbox } from "../lib";
import { choices } from "../../state/choices";
import { LONG_WAIT_SECONDS, formatDuration, formatReset } from "../../state/outside";
import { providerDot, providerLabel } from "../../state/pame";
import { pt } from "../../state/providerStrings";
import { modelPicks, offered, parsePick, settledLine, tfs } from "../../state/turnFailedStrings";
import { provDot, TOOL_LINK } from "../dock/look";
import { followLink, settingsHref } from "../../state/router";
import { createTicker } from "./ticker";
import { useAskerName } from "./askerContext";
import { cw } from "./cardWords";
import { InvestigateButton } from "../InvestigateButton";
import { conversationRef, type ErrorContext } from "../../state/investigate";

type TurnFailedRecord = Extract<Card, { kind: "turn-failed" }>;

/** Settings › Providers & models, at its tiers, where a tier is mapped to a model. */
const providersHref = () => `${settingsHref("agents/model-tiers")}#tiers`;

/**
 * "Claude Code asks to wait 4 hr 12 min (until 18:30)": a subscription's limit can be hours away,
 * so a long wait names its clock time; a short one its length alone.
 */
function waitLine(provider: string, seconds: number, shownAt: number): string {
  const values = { provider: providerLabel(choices.options, provider), duration: formatDuration(seconds) };
  if (seconds < LONG_WAIT_SECONDS) return pt("wait", values);
  return pt("wait.until", { ...values, when: formatReset((shownAt + seconds * 1000) / 1000) });
}

const REASON: Record<TurnFailedReason, string> = {
  "provider-unavailable": "the provider is unavailable",
  "rate-limit": "rate limit",
  "context-full": "context full",
  authentication: "the provider refused the key or the sign-in",
  "compaction-failed": "compaction failed",
  interrupted: "Papote restarted",
  "no-tier-mapped": "no model for this tier",
  other: "an error",
};

/** What Investigate tells of a failed turn: the provider's message, its reason, provider and model. */
function turnFailedContext(card: TurnFailedRecord): ErrorContext {
  const d = card.data;
  const details: Record<string, string> = { Provider: d.provider, Model: d.model, "Card kind": card.kind };
  if (d.retryAfterSeconds !== undefined) details["Try again after (s)"] = String(d.retryAfterSeconds);
  return {
    surface: "turn-failed",
    message: d.message === "" ? `The turn stopped: ${REASON[d.reason]}` : d.message,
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
  const asker = useAskerName();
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

  return (
    <fieldset class={cx(REQ_BAD, "min-inline-0")} aria-label={`The turn stopped: ${REASON[data().reason]}`}>
      <CardTitle icon={<Glyph name="triangle-alert" />} kind="turn-failed">
        <span>The turn stopped: {REASON[data().reason]}</span>
      </CardTitle>
      <div class="flex items-center gap-2 text-xs">
        <span class={provDot(providerDot(data().provider))} aria-hidden="true" />
        {data().provider} · {data().model}
      </div>
      <Switch>
        <Match when={shown().resume}>
          <p class={LINE}>{cw("turnFailed.interrupted", { agent: asker() })}</p>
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
          <Show when={data().message}><div class={CODE_BLOCK}>{data().message}</div></Show>
          <Show when={left() > 0}>
            <div class="flex flex-wrap items-center gap-x-2 text-xs text-bad-text" role="timer" data-wait>
              <span>{waitLine(data().provider, data().retryAfterSeconds ?? 0, props.card.createdAt)}</span>
              <b>{pt("wait.left", { duration: formatDuration(left()) })}</b>
            </div>
          </Show>
          <Show when={data().reason === "no-tier-mapped"}>
            <p class={LINE} data-no-tier="">
              {tfs("providers.hint")}{" "}
              <a class={TOOL_LINK} href={providersHref()} data-link="providers" onClick={(e) => { followLink(e, providersHref()); }}>
                {tfs("providers.link")}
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
          <div class={ACTIONS}>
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
                tone={shown().retry ? undefined : "primary"}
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
