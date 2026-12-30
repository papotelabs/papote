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

/**
 * The turns' view; the name of the agent that asked a card (the past); and of the agent that reads
 * its answer when its turn goes on (what comes next): a nested run's called agent, whom the core
 * takes the run up with, else the conversation's current agent.
 */
export interface ConversationTurns {
  turn: TurnView;
  cardAsker: (card: string) => string;
  cardNext: (card: string) => string;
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
      heads: heads(),
      completed: id !== undefined && snapshot().turns[id]?.status === "completed",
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
  // Waiting proves nothing of who asked: the person may have changed the agent since.
  const cardAsker = (card: string): string => {
    const name = askers().get(card);
    return name ? label(name) : cvt("agent.unknown");
  };
  const cardNext = (card: string): string => {
    const c = snapshot().cards[card];
    const called = c === undefined ? undefined : snapshot().turns[c.turnId]?.parent?.agent;
    return called ? label(called) : agent();
  };
  return { turn, cardAsker, cardNext };
}
