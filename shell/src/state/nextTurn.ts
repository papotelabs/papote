// What a change on the agent chip leaves to the next turn (wiki: Agent protocol, The agent chip).
// A turn running when the person changes the chip takes the approval level at its next action,
// and a model or effort at its next model call on Papote's own loop; an agent or provider change,
// or a model or effort on an outside agent, waits for the next turn. `conversation.choose` answers
// those fields (`nextTurn`); the chip gathers them while the turn runs and says which wait.

import type { ChoiceField } from "@bindings/ChoiceField";
import type { ConversationState } from "@bindings/ConversationState";
import { listText } from "./catalog";
import { pm, type PameKey } from "./pameStrings";

/** The fields, in the order the chip's panel draws them. */
const FIELDS: readonly ChoiceField[] = ["agent", "provider", "model", "effort"];

const isChoiceField = (value: unknown): value is ChoiceField => FIELDS.some((f) => f === value);

/** A turn runs: working, or waiting on a card within it. */
export function turnRunning(state: ConversationState): boolean {
  return state === "working" || state === "needs-you";
}

/**
 * The fields a chip's `onChoose` answered as left to the next turn (`chooseFor`'s answer); none
 * for a place whose choose answers nothing (the New-conversation form, Home).
 */
export function nextTurnOf(answer: unknown): ChoiceField[] {
  return Array.isArray(answer) ? answer.filter(isChoiceField) : [];
}

/** The fields waiting before, with those of a new answer, once each, in the panel's order. */
export function mergeNextTurn(before: readonly ChoiceField[], added: readonly ChoiceField[]): ChoiceField[] {
  return FIELDS.filter((f) => before.includes(f) || added.includes(f));
}

/** The note under the chip's panel: which fields the running turn keeps; null when none does. */
export function nextTurnNote(fields: readonly ChoiceField[]): string | null {
  const shown = FIELDS.filter((f) => fields.includes(f));
  if (shown.length === 0) return null;
  return pm("nextTurn.note", { fields: listText(shown.map((f) => pm(FIELD_WORDS[f]))) });
}

/** Each field's word in the note. */
const FIELD_WORDS: Readonly<Record<ChoiceField, PameKey>> = {
  agent: "nextTurn.agent",
  provider: "nextTurn.provider",
  model: "nextTurn.model",
  effort: "nextTurn.effort",
};
