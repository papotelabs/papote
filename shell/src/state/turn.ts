// Where the live turn of a conversation stands, for its one moving mark (logo mockup, in-app.html
// screen 5): thinking before a reply, a tool running, the reply being written, or failed; or still,
// waiting for a free process place. Read from
// what the snapshot holds (message status and blocks, tool results, turn-failed cards, the turns' start
// and end); pure, so the rules are tested without a page.

import type { Block } from "@bindings/Block";
import type { Turn } from "@bindings/Turn";

/** Past this, a wait's line says "still thinking" (the mark glides from the start). */
export const LONG_WAIT_MS = 10_000;

/** What the rules read of a message: never its text, so streaming does not rerun them. */
export interface TurnMessage {
  readonly id: string;
  readonly turnId: string;
  readonly role: string;
  readonly status: string;
  readonly createdAt: number;
  readonly blocks: readonly Block[];
}

export type TurnLive =
  /** Nothing moves: no turn, a finished one, or one waiting on the person (its card says so). */
  | { readonly kind: "idle" }
  /**
   * No word yet. `at`: the reply the line belongs to, or null when the reply has no message yet (the
   * line follows the person's). `head`: that reply opens the turn, so the line is its name line.
   * `since`: when the wait began (the turn's start for the wait that opens it), or null when the
   * snapshot does not say (the view then counts from when it saw it).
   */
  | { readonly kind: "thinking"; readonly turn: string; readonly at: string | null; readonly head: boolean; readonly since: number | null }
  /**
   * Nothing runs: the turn waits for a free process place (the workspace's limit on processes at
   * once is reached). `at` and `head` as a wait's; `since`: when this wait for a place began.
   */
  | { readonly kind: "place"; readonly turn: string; readonly at: string | null; readonly head: boolean; readonly since: number }
  /** A tool runs: the mark is in its row. */
  | { readonly kind: "tool"; readonly turn: string; readonly call: string }
  /** The reply streams in: the mark heads the turn, its tail out. */
  | { readonly kind: "writing"; readonly turn: string; readonly head: string }
  /** The turn failed: one piece tipped out, on its name line. */
  | { readonly kind: "error"; readonly turn: string; readonly head: string | null };

export const IDLE: TurnLive = { kind: "idle" };

/** A wait, drawn on a line of its own: the model's (thinking), or for a free place. */
export type TurnWait = Extract<TurnLive, { kind: "thinking" | "place" }>;

/** The live turn when it waits, else null. */
export function waitOf(live: TurnLive): TurnWait | null {
  return live.kind === "thinking" || live.kind === "place" ? live : null;
}

/** The messages of the last turn, in order: `ordered` are all of them, oldest first. */
export function lastTurn<M extends TurnMessage>(ordered: readonly M[]): M[] {
  const last = ordered.at(-1);
  if (last === undefined) return [];
  let start = ordered.length - 1;
  while (start > 0 && ordered[start - 1]?.turnId === last.turnId) start--;
  return ordered.slice(start);
}

/** The first reply of each turn: the message that carries the turn's name line. */
export function turnHeads(ordered: readonly TurnMessage[]): Set<string> {
  const seen = new Set<string>();
  const heads = new Set<string>();
  for (const m of ordered) {
    if (m.role !== "assistant" || seen.has(m.turnId)) continue;
    seen.add(m.turnId);
    heads.add(m.id);
  }
  return heads;
}

/**
 * Where the last turn stands. `turn`: its messages, oldest first (lastTurn); `working`: the
 * conversation is `working`; `failed`: a turn-failed card names this turn; `hasResult`: whether a
 * tool call has its result yet; `startedAt`: the turn's start, from its record (null without one);
 * `placeSince`: since when the conversation waits for a free process place (its header's
 * `waitingForPlaceSince`), null or absent when it does not.
 */
export function liveTurn(
  turn: readonly TurnMessage[],
  options: { working: boolean; failed: boolean; hasResult: (call: string) => boolean; startedAt: number | null; placeSince?: number | null },
): TurnLive {
  const first = turn[0];
  if (first === undefined) return IDLE;
  const id = first.turnId;
  const replies = turn.filter((m) => m.role === "assistant");
  const head = replies[0]?.id ?? null;
  if (options.failed || turn.some((m) => m.status === "interrupted")) return { kind: "error", turn: id, head };
  if (!options.working) return IDLE;

  const reply = replies.at(-1);
  // Waiting for a place, no process runs for it, whatever its last reply holds: the line follows the
  // person's message for the wait that opens the turn, the last reply for one in its middle.
  if (typeof options.placeSince === "number") {
    return { kind: "place", turn: id, at: reply?.id ?? null, head: reply === undefined, since: options.placeSince };
  }
  // The wait that opens the turn counts from its start, the same across a reload.
  const opened = options.startedAt ?? first.createdAt;
  if (reply === undefined) return { kind: "thinking", turn: id, at: null, head: true, since: opened };
  const lastBlock = reply.blocks.at(-1);
  if (reply.status === "streaming") {
    if (lastBlock?.type === "text" && head !== null) return { kind: "writing", turn: id, head };
    // The model is still writing the call: its row shows it coming.
    if (lastBlock?.type === "toolCall") return { kind: "tool", turn: id, call: lastBlock.id };
    return reply.id === head
      ? { kind: "thinking", turn: id, at: reply.id, head: true, since: opened }
      : { kind: "thinking", turn: id, at: reply.id, head: false, since: reply.createdAt };
  }
  const call = runningCall(reply.blocks, options.hasResult);
  if (call !== null) return { kind: "tool", turn: id, call };
  // Every call answered, the next reply not started: the wait began with the last result.
  return { kind: "thinking", turn: id, at: reply.id, head: false, since: lastResultAt(turn) };
}

/** When the turn's last tool result came, or null without one. */
function lastResultAt(turn: readonly TurnMessage[]): number | null {
  let at: number | null = null;
  for (const m of turn) if (m.role === "tool" && (at === null || m.createdAt > at)) at = m.createdAt;
  return at;
}

/** The first tool call of a reply still without its result (calls run in order), or null. */
function runningCall(blocks: readonly Block[], hasResult: (call: string) => boolean): string | null {
  for (const b of blocks) if (b.type === "toolCall" && !hasResult(b.id)) return b.id;
  return null;
}

/** How long a turn took, once it completed; null while it runs or waits on a card, or when it was stopped. */
export function turnDuration(turn: Pick<Turn, "status" | "startedAt" | "endedAt"> | undefined): number | null {
  if (turn?.endedAt === undefined || turn.status !== "completed") return null;
  return Math.max(0, turn.endedAt - turn.startedAt);
}

/** Where a completed turn says how long it took, and that time. */
export interface DoneLine {
  readonly ms: number;
  readonly place: "head" | "tail";
}

/**
 * Where a completed turn says how long it took (logo mockup, in-app.html screen 5), by message id.
 * The conversation's last turn says it on its name line, with the mark (`head`); an earlier one on
 * a muted line after its last reply (`tail`). A turn still going, stopped (a turn-failed card answered
 * with Stop included) or without a reply says nothing. `turns`: the snapshot's records, by run id.
 */
export function doneLines(
  ordered: readonly TurnMessage[],
  turns: Readonly<Record<string, Pick<Turn, "status" | "startedAt" | "endedAt"> | undefined>>,
): Map<string, DoneLine> {
  const out = new Map<string, DoneLine>();
  const last = ordered.at(-1)?.turnId;
  const firstReply = new Map<string, string>();
  const lastReply = new Map<string, string>();
  for (const m of ordered) {
    if (m.role !== "assistant") continue;
    if (!firstReply.has(m.turnId)) firstReply.set(m.turnId, m.id);
    lastReply.set(m.turnId, m.id);
  }
  for (const [turn, head] of firstReply) {
    const ms = turnDuration(turns[turn]);
    if (ms === null) continue;
    if (turn === last) out.set(head, { ms, place: "head" });
    else out.set(lastReply.get(turn) ?? head, { ms, place: "tail" });
  }
  return out;
}
