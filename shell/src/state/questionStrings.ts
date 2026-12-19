// The words of a settled question card's answers ("Colour Violet · note “…” · Tests dismissed"),
// by key, in one place (the shell has no i18n layer yet: wiki, UI component guidelines, "What
// exists"). The questions' headers and the person's answers are shown as they are.

import { catalogue } from "./catalog";

const EN = {
  "answer.header": "Question {n}",
  "answer.dismissed": "dismissed",
  "answer.other": "“{text}”",
  "answer.chosenSep": ", ",
  "answer.note": "{chosen} · note “{note}”",
  "answer.noteOnly": "note “{note}”",
  "answer.unanswered": "not answered",
  "answer.line": "{header}: {text}",
  "answer.sep": " · ",
} as const;

export type QuestionKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const qs = catalogue(EN).t;
