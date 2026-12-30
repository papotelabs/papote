// Where the conversation's turns stand, for its messages (TurnLines.tsx), and who wrote each reply
// and asked each card (state/replyAuthor.ts). None of it reads streamed text, so tokens coming in do
// not rerun it.

import type { ConversationSnapshot } from "@bindings/ConversationSnapshot";
import type { Message } from "@bindings/Message";
import { createMemo } from "solid-js";
import { agentsOf } from "../../state/choices";
import { processLimitHref } from "../../state/claudeSettings";
import { cvt } from "../../state/conversationStrings";
import { agentLabel } from "../../state/pame";
import { authorHeads, cardAuthors, replyAuthors } from "../../state/replyAuthor";
import { doneLines, lastTurn, liveTurn } from "../../state/turn";
import { tt } from "../../state/turnStrings";
import type { TurnView } from "./TurnLines";

/** The turns' view, and the name of the agent that asked a card (`pending`: it still waits on the person). */
export interface ConversationTurns {
  turn: TurnView;
  cardAsker: (card: string, pending: boolean) => string;
}

/**
 * The first reply of each turn and each change of author carry the name line; the live turn's place
 * and state; how long each completed turn took (its record in `turns`, so a reload says it too).
 * The live turn's wait line keeps the conversation's current agent, whose step comes next.
 */
export function createTurnView(snapshot: () => ConversationSnapshot, items: () => readonly string[], hasResult: (call: string) => boolean): ConversationTurns {
  const ordered = createMemo(() => {
    const out: Message[] = [];
    for (const key of items()) {
      const m = key.startsWith("m:") ? snapshot().messages[key.slice(2)] : undefined;
      if (m) out.push(m);
    }
    return out;
  });
  const authors = createMemo(() => replyAuthors(ordered(), snapshot().turns));
  const heads = createMemo(() => authorHeads(ordered(), authors()));
  const askers = createMemo(() => cardAuthors(items(), snapshot().messages, snapshot().cards, authors(), snapshot().turns));
  const failedTurns = createMemo(() => {
    const out = new Set<string>();
    for (const c of Object.values(snapshot().cards)) if (c.kind === "turn-failed" && c.owner === "papote") out.add(c.turnId);
    return out;
  });
  const current = createMemo(() => lastTurn(ordered()));
  const working = () => snapshot().conversation.state === "working";
  const live = createMemo(() => {
    const t = current();
    const id = t[0]?.turnId;
    return liveTurn(t, {
      working: working(),
      failed: id !== undefined && failedTurns().has(id),
      hasResult,
      startedAt: id === undefined ? null : snapshot().turns[id]?.startedAt ?? null,
      placeSince: snapshot().conversation.waitingForPlaceSince ?? null,
    });
  });
  const done = createMemo(() => doneLines(ordered(), snapshot().turns));
  const label = (name: string) => agentLabel(name, agentsOf(snapshot().conversation.workspace));
  const agent = () => label(snapshot().conversation.agent);
  const turn: TurnView = {
    agent,
    author: (message) => {
      const name = authors().get(message);
      return name ? label(name) : tt("author.unknown");
    },
    isHead: (id) => heads().has(id),
    live,
    done: (id) => done().get(id),
    limitHref: () => processLimitHref(snapshot().conversation.workspace),
  };
  const cardAsker = (card: string, pending: boolean): string => {
    const name = askers().get(card);
    if (name) return label(name);
    // A card that still waits was asked by the run going on now; an older one by nobody it proves.
    return pending ? agent() : cvt("agent.unknown");
  };
  return { turn, cardAsker };
}
