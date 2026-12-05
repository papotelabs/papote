// The counted words of the conversation cards (question, budget-paused), by key, in one place (the
// shell has no i18n layer yet: wiki, UI component guidelines, "What exists").

import { plural } from "./catalog";

const EN = {
  "questions.one": "{count} question from the Assistant",
  "questions.other": "{count} questions from the Assistant",
  "dismissed.one": "You dismissed the question",
  "dismissed.other": "You dismissed the questions",
  "steps.one": "{count} step",
  "steps.other": "{count} steps",
} as const;

const forms = EN as Readonly<Record<string, string>>;

/** `1 question from the Assistant`, `2 questions from the Assistant`. */
export function questionsTitle(count: number): string {
  return plural(forms, "questions", count);
}

/** What the settled question card says after the person dismissed it. */
export function questionsDismissed(count: number): string {
  return plural(forms, "dismissed", count);
}

/** `1 step`, `5 steps`. */
export function stepsCount(count: number): string {
  return plural(forms, "steps", count);
}
