// The counted words of the conversation cards (question, budget-paused), by key, in one place (the
// shell has no i18n layer yet: wiki, UI component guidelines, "What exists").

import { listText, plural } from "./catalog";

const EN = {
  "questions.one": "{count} question from the Assistant",
  "questions.other": "{count} questions from the Assistant",
  "dismissed.one": "You dismissed the question",
  "dismissed.other": "You dismissed the questions",
  /** The same, naming them by their headers: `{names}` is a list ("Layout, Checks, and Ship"). */
  "dismissedNamed.one": "You dismissed: {names}",
  "dismissedNamed.other": "You dismissed: {names}",
  "steps.one": "{count} step",
  "steps.other": "{count} steps",
} as const;

const forms = EN as Readonly<Record<string, string>>;

/** `1 question from the Assistant`, `2 questions from the Assistant`. */
export function questionsTitle(count: number): string {
  return plural(forms, "questions", count);
}

/**
 * What the settled question card says after the person dismissed it, naming the questions by their
 * headers (a question without one by its text, cut); with no names at all, how many.
 */
export function questionsDismissed(questions: readonly { header: string; question: string }[]): string {
  const names = questions.map((q) => nameOf(q)).filter((n) => n !== "");
  if (names.length === 0) return plural(forms, "dismissed", questions.length);
  return plural(forms, "dismissedNamed", names.length, { names: listText(names) });
}

/** Most characters of a question's text standing for it when it has no header. */
const NAME_CHARS = 40;

function nameOf(q: { header: string; question: string }): string {
  const header = q.header.trim();
  if (header !== "") return header;
  const text = q.question.trim();
  return text.length > NAME_CHARS ? `${text.slice(0, NAME_CHARS - 1).trimEnd()}…` : text;
}

/** `1 step`, `5 steps`. */
export function stepsCount(count: number): string {
  return plural(forms, "steps", count);
}
