// The `agent-call` card (`papote.call_agent`, mode `nested`): what its one line says. The card's
// data holds only the agent, the task and the nested run's turn id; the live state, the cost and the
// duration are read from that turn in the conversation's `turns`. Once the card carries its saved
// outcome, that outcome is what it says. The card has no status and never waits for the person.

import type { AgentCallEnd } from "@bindings/AgentCallEnd";
import type { Card } from "@bindings/Card";
import type { Turn } from "@bindings/Turn";
import { createSignal } from "solid-js";
import { catalogue } from "./catalog";
import { formatCost } from "./format";
import { formatDuration } from "./outside";

export type AgentCallRecord = Extract<Card, { kind: "agent-call" }>;

/** What the line says: the run's live state, or how it ended once that is saved. */
export type AgentCallState = "running" | "waiting" | "completed" | "stopped" | "interrupted";

const EN = {
  state_running: "running",
  state_waiting: "waiting for you",
  state_completed: "completed",
  state_stopped: "stopped",
  state_interrupted: "interrupted",
  called: "Called",
  show: "Show messages",
  hide: "Hide messages",
  folded: "The messages of this run are hidden.",
} as const;

export type AgentCallKey = keyof typeof EN;

/** The words of the card, in one place (the shell has no i18n layer yet). */
export const acs: (key: AgentCallKey) => string = catalogue(EN).t;

/** The saved outcome of a card, or null while its run is not over. */
export function savedEnd(outcome: Card["outcome"]): AgentCallEnd | null {
  if (typeof outcome !== "object" || outcome === null || !("outcome" in outcome)) return null;
  const end: unknown = outcome.outcome;
  return end === "completed" || end === "stopped" || end === "interrupted" ? end : null;
}

/**
 * The state the line shows: the saved outcome when there is one, else the run's turn status. A run
 * whose turn is not (yet) in `turns` counts as running.
 */
export function agentCallState(outcome: Card["outcome"], turn: Turn | undefined): AgentCallState {
  return savedEnd(outcome) ?? turn?.status ?? "running";
}

/** The task's first non-empty line. */
export function firstLine(task: string): string {
  return task.split(/\r?\n/).find((l) => l.trim() !== "")?.trim() ?? "";
}

/** The run's cost and duration, as the line shows them; `now` counts a run that has not ended. */
export function agentCallFigures(turn: Turn | undefined, now: number): { cost: string; duration: string } | null {
  if (turn === undefined) return null;
  const end = turn.endedAt ?? now;
  return { cost: formatCost(turn.costMicros), duration: formatDuration(Math.max(0, (end - turn.startedAt) / 1000)) };
}

/** Whether the line is still moving: its duration counts up. */
export function isLive(state: AgentCallState): boolean {
  return state === "running" || state === "waiting";
}

/**
 * The card as a conversation's "needs you" reads it: only a `pending` status counts, as for every
 * card. The core gives this card no status (it waits for nobody), so it never counts in practice.
 */
export function agentCallNeedsYou(card: Pick<AgentCallRecord, "status">): boolean {
  return card.status === "pending";
}

// The nested runs the person folded away: their messages leave the conversation until shown again.
// Open by default. A card of a folded run that waits for an answer is never hidden.
const [folded, setFolded] = createSignal<ReadonlySet<string>>(new Set());

/** Whether the messages of nested run `run` are folded. */
export const isFolded = (run: string): boolean => folded().has(run);

/** Folds the run's messages away, or shows them again. */
export function toggleFold(run: string): void {
  const next = new Set(folded());
  if (!next.delete(run)) next.add(run);
  setFolded(next);
}

/** Whether an item of turn `turnId` is left out of the conversation: its run is folded and it waits for nobody. */
export function hiddenByFold(turnId: string | undefined, waitsForYou: boolean): boolean {
  return turnId !== undefined && !waitsForYou && folded().has(turnId);
}
