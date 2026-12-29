// Parts every core card shares: the title row, the settled line, sending an answer. The title
// row and the settled line hold the card's Explain "?" (ExplainButton.tsx).

import type { CardAnswer } from "@bindings/CardAnswer";
import type { CardStatus } from "@bindings/CardStatus";
import { Show, createSignal, type JSX } from "solid-js";
import { answerCard, messageOf } from "../../state/client";
import { CARD_HEAD, CARD_HEAD_BAR, CARD_HEAD_END, CARD_HEAD_TITLE, CARD_HEAD_TITLE_WEIGHT, SETTLED_TONE, SETTLED_WHEN } from "./look";
import { BADGE_CORE, PLUG_ICO } from "../look";
import { cx } from "../lib/native";
import { InvestigateError } from "../InvestigateButton";
import { EXPLAIN_IN_LINE, EXPLAIN_IN_ROW, ExplainHere } from "../ExplainButton";
import { cardBadge } from "./cardWords";

/** A card's icon on its small tile, decorative (the title says what the card is). */
export function CardIcon(props: { children: JSX.Element }) {
  return <span class={PLUG_ICO} aria-hidden="true">{props.children}</span>;
}

/**
 * The head every card shares, whoever draws it: its icon, its title, then its badge (what the card
 * is, in words) and Explain's "?" together at the row's end (look.ts CARD_HEAD). `bar`: drawn as a
 * bar over the card's body. `badgeClass`: the badge's tone, the core's when absent.
 */
export function CardHead(props: {
  icon: JSX.Element;
  badge: string;
  badgeClass?: string;
  bar?: boolean;
  titleId?: string;
  children: JSX.Element;
}) {
  return (
    <div class={cx(CARD_HEAD, props.bar === true && CARD_HEAD_BAR)} data-card-head="">
      {props.icon}
      <div class={cx(CARD_HEAD_TITLE, CARD_HEAD_TITLE_WEIGHT[props.bar === true ? "bar" : "plain"])} id={props.titleId}>
        {props.children}
      </div>
      <span class={CARD_HEAD_END}>
        <span class={props.badgeClass ?? BADGE_CORE} data-card-badge="">{props.badge}</span>
        <ExplainHere class={EXPLAIN_IN_ROW} />
      </span>
    </div>
  );
}

/** The head of a core card of `kind`: its glyph on the tile, its words, its kind's badge in words. */
export function CardTitle(props: { icon: JSX.Element; kind: string; children: JSX.Element }) {
  return (
    <CardHead icon={<CardIcon>{props.icon}</CardIcon>} badge={cardBadge(props.kind)}>
      {props.children}
    </CardHead>
  );
}

/** What a card collapses to once settled: one line saying what the person chose, Explain's "?" at its end. */
export function Settled(props: { tone: "ok" | "no" | "bad"; children: JSX.Element }) {
  return (
    <output class={SETTLED_TONE[props.tone]} data-settled="true">
      <span class={SETTLED_WHEN}>Settled</span>
      {props.children}
      <ExplainHere class={EXPLAIN_IN_LINE} />
    </output>
  );
}

/** The card an answer goes to: its id, and whether it still waits (`pending`). */
export interface AnswerTarget {
  id: string;
  status: CardStatus | null;
}

/**
 * Sending an answer: one at a time, the failure shown on the card, in the words `describe` gives
 * (the shell's usual ones when absent). Once an answer is taken the card stays busy while it is
 * still `pending`: the reply can come before the patch that settles it, and a second press would
 * only meet "already answered". A card that waits for nobody (`status` null) is free again.
 */
export function createAnswer(card: () => AnswerTarget, describe: (error: unknown) => string = messageOf) {
  const [sending, setSending] = createSignal(false);
  const [taken, setTaken] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  const busy = () => sending() || (taken() && card().status === "pending");
  const send = async (answer: CardAnswer) => {
    if (busy()) return;
    setSending(true);
    setError(null);
    try {
      await answerCard(card().id, answer);
      setTaken(true);
    } catch (err) {
      setError(describe(err));
    } finally {
      setSending(false);
    }
  };
  return { busy, error, send };
}

/** A card's failed answer, with Investigate (`area`: which card, "Card: answer" when absent). */
export function AnswerError(props: { error: string | null; area?: string }) {
  return (
    <Show when={props.error}>
      {(m) => <><p class="text-xs text-bad-text" role="alert">{m()}</p><InvestigateError surface="card" area={props.area ?? "Card: answer"} message={m()} /></>}
    </Show>
  );
}
