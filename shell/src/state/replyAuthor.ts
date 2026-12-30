// Who wrote each reply of a conversation, and who asked each of its cards, from what the record
// proves: a reply's own `agent`; for one saved before that was recorded, its nested run's called
// agent (`parent.agent`) or another reply of the same turn that names its agent, but only when the
// turn was never handed over (`handedFrom`), since a handoff changes the author inside one turn.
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
  // The first agent a reply of each turn names: every reply of a turn never handed over shares it.
  const named = new Map<string, string>();
  for (const m of ordered) if (m.role === "assistant" && m.agent && !named.has(m.turnId)) named.set(m.turnId, m.agent);
  const out = new Map<string, string | null>();
  for (const m of ordered) {
    if (m.role !== "assistant") continue;
    if (m.agent) { out.set(m.id, m.agent); continue; }
    const turn = turns[m.turnId];
    out.set(m.id, neverHanded(turn) ? turn?.parent?.agent ?? named.get(m.turnId) ?? null : null);
  }
  return out;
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
 * it, else its nested run's called agent when the turn was never handed over; null where nothing
 * proves it. `items`: the timeline's keys (`m:<id>`, `k:<id>`), in order.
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
      const turn = turns[c.turnId];
      const fromRun = neverHanded(turn) ? turn?.parent?.agent ?? null : null;
      out.set(c.id, lastAuthor.get(c.turnId) ?? fromRun);
    }
  }
  return out;
}
