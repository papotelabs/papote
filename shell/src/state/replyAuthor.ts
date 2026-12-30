// Who wrote each reply of a conversation, and who asked each of its cards, from what the record
// proves: a reply's own `agent`; for one saved before that was recorded, its nested run's called
// agent (`parent.agent`: the core takes a nested run up only with that agent), and only when the
// run was never handed over (`handedFrom`), since a handoff changes the author inside one turn.
// Another reply of the same turn proves nothing: the person may change the agent while a card
// waits, and the resumed turn keeps its id under the new agent without touching `handedFrom`.
// Without proof the author is unknown (null): the view then names nobody, never the conversation's
// current agent. Pure, so the rules are tested without a page.

import type { Turn } from "@bindings/Turn";

/** What the rules read of a message: never its text, so streaming does not rerun them. */
export interface AuthorMessage {
  readonly id: string;
  readonly turnId: string;
  readonly role: string;
  readonly agent?: string | undefined;
}

type TurnRecords = Readonly<Record<string, Pick<Turn, "parent" | "handedFrom"> | undefined>>;

/** Whether the turn's record says it was never handed over (no record: unknown, so not proven). */
function neverHanded(turn: Pick<Turn, "handedFrom"> | undefined): boolean {
  return turn !== undefined && (turn.handedFrom?.length ?? 0) === 0;
}

/**
 * The internal name of each reply's author, by message id; null where nothing proves it. `ordered`:
 * the conversation's messages, oldest first; `turns`: the snapshot's turn records, by run id.
 */
export function replyAuthors(ordered: readonly AuthorMessage[], turns: TurnRecords): Map<string, string | null> {
  const out = new Map<string, string | null>();
  for (const m of ordered) {
    if (m.role !== "assistant") continue;
    if (m.agent) { out.set(m.id, m.agent); continue; }
    out.set(m.id, nestedAgent(turns[m.turnId]));
  }
  return out;
}

/** A nested run's called agent, when its run was never handed over; else null. */
function nestedAgent(turn: Pick<Turn, "parent" | "handedFrom"> | undefined): string | null {
  return neverHanded(turn) ? turn?.parent?.agent ?? null : null;
}

/**
 * The replies that carry a name line: the first of each turn, and one whose author is not the
 * previous reply's of its turn (a handoff), so a change of author shows where it happens.
 */
export function authorHeads(ordered: readonly AuthorMessage[], authors: ReadonlyMap<string, string | null>): Set<string> {
  const previous = new Map<string, string | null>();
  const heads = new Set<string>();
  for (const m of ordered) {
    if (m.role !== "assistant") continue;
    const author = authors.get(m.id) ?? null;
    if (!previous.has(m.turnId) || previous.get(m.turnId) !== author) heads.add(m.id);
    previous.set(m.turnId, author);
  }
  return heads;
}

/** What the rules read of a card. */
export interface AuthorCard {
  readonly id: string;
  readonly turnId: string;
}

/**
 * The agent that asked each card, by card id: the author of the last reply of its turn drawn before
 * it (the reply whose tool call raised it: the turn's next reply starts only once its calls are
 * answered), else its nested run's called agent when the run was never handed over; null where
 * nothing proves it. A card no call raised (a failed turn's) may follow a change of agent: what it
 * says of the turn's next step names the conversation's agent, never this one (askerContext.ts).
 * `items`: the timeline's keys (`m:<id>`, `k:<id>`), in order.
 */
export function cardAuthors(
  items: readonly string[],
  messages: Readonly<Record<string, AuthorMessage | null | undefined>>,
  cards: Readonly<Record<string, AuthorCard | undefined>>,
  authors: ReadonlyMap<string, string | null>,
  turns: TurnRecords,
): Map<string, string | null> {
  const lastAuthor = new Map<string, string | null>();
  const out = new Map<string, string | null>();
  for (const key of items) {
    if (key.startsWith("m:")) {
      const m = messages[key.slice(2)];
      if (m?.role === "assistant") lastAuthor.set(m.turnId, authors.get(m.id) ?? null);
    } else if (key.startsWith("k:")) {
      const c = cards[key.slice(2)];
      if (!c) continue;
      out.set(c.id, lastAuthor.get(c.turnId) ?? nestedAgent(turns[c.turnId]));
    }
  }
  return out;
}
