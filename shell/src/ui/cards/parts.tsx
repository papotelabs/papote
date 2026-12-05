// Parts every core card shares: the title row, the settled line, sending an answer.

import type { CardAnswer } from "@bindings/CardAnswer";
import { Show, createSignal, type JSX } from "solid-js";
import { answerCard, messageOf } from "../../state/client";
import { REQ_TITLE, SETTLED_TONE, SETTLED_WHEN } from "./look";
import { BADGE_CORE, PLUG_ICO } from "../look";

/** The title row every core card shares: icon, words, then the kind and owner (`owner={false}`: the kind alone). */
export function CardTitle(props: { icon: JSX.Element; kind: string; owner?: boolean; children: JSX.Element }) {
  return (
    <div class={REQ_TITLE}>
      <span class={PLUG_ICO} aria-hidden="true">{props.icon}</span>
      {props.children}
      <span class="flex-1" />
      <span class={BADGE_CORE}>{props.owner === false ? props.kind : `${props.kind} · Papote`}</span>
    </div>
  );
}

/** What a card collapses to once settled: one line saying what the person chose. */
export function Settled(props: { tone: "ok" | "no" | "bad"; children: JSX.Element }) {
  return (
    <output class={SETTLED_TONE[props.tone]} data-settled="true">
      <span class={SETTLED_WHEN}>Settled</span>
      {props.children}
    </output>
  );
}

/**
 * Sending an answer: one at a time, the failure shown on the card, in the words `describe` gives
 * (the shell's usual ones when absent).
 */
export function createAnswer(card: () => string, describe: (error: unknown) => string = messageOf) {
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const send = async (answer: CardAnswer) => {
    if (busy()) return;
    setBusy(true);
    setError(null);
    try {
      await answerCard(card(), answer);
    } catch (err) {
      setError(describe(err));
    } finally {
      setBusy(false);
    }
  };
  return { busy, error, send };
}

export function AnswerError(props: { error: string | null }) {
  return <Show when={props.error}>{(m) => <p class="text-xs text-bad-text" role="alert">{m()}</p>}</Show>;
}
