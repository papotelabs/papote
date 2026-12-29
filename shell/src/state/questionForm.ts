// The state of a question card's form while the person fills it, and the answer it sends.
// Pure, so the rules (Other, notes, dismissing every question) are tested without a DOM.

import type { AttachmentId } from "@bindings/AttachmentId";
import type { CardAnswer } from "@bindings/CardAnswer";
import type { QuestionAnswer } from "@bindings/QuestionAnswer";
import type { QuestionData } from "@bindings/QuestionData";
import { qs } from "./questionStrings";

export interface QuestionDraft {
  /** Labels chosen; one at most for a single-choice question. */
  selected: string[];
  /** "Other" is chosen. */
  otherOn: boolean;
  otherText: string;
  notes: string;
  dismissed: boolean;
}

export function emptyDrafts(data: QuestionData): QuestionDraft[] {
  return data.questions.map(() => ({ selected: [], otherOn: false, otherText: "", notes: "", dismissed: false }));
}

/** Chooses an option: replaces the choice for a single-choice question, toggles for several. */
export function choose(draft: QuestionDraft, label: string, multi: boolean): QuestionDraft {
  if (!multi) return { ...draft, selected: [label], otherOn: false };
  const on = draft.selected.includes(label);
  return { ...draft, selected: on ? draft.selected.filter((l) => l !== label) : [...draft.selected, label] };
}

/** Turns "Other" on (single choice: instead of the options) or toggles it (several). */
export function chooseOther(draft: QuestionDraft, multi: boolean, on = true): QuestionDraft {
  if (!multi) return { ...draft, selected: on ? [] : draft.selected, otherOn: on };
  return { ...draft, otherOn: on };
}

/**
 * The question says something: a choice, Other's text, notes, an image, or it is dismissed.
 * `images`: the question's ready images; one alone says something.
 */
function saysSomething(draft: QuestionDraft, images: number): boolean {
  return (
    draft.dismissed ||
    draft.selected.length > 0 ||
    (draft.otherOn && draft.otherText.trim() !== "") ||
    draft.notes.trim() !== "" ||
    images > 0
  );
}

/**
 * Submit is possible once the card says anything: a question left blank is sent unanswered
 * (no choice, no Other, not dismissed), so the person may answer some and ask in the notes.
 * `images`: each question's ready images.
 */
export function canSubmit(drafts: readonly QuestionDraft[], images: readonly (readonly AttachmentId[])[] = []): boolean {
  return drafts.some((d, i) => saysSomething(d, images[i]?.length ?? 0));
}

/**
 * The `card.answer` payload; every question dismissed declines the card on the backend. A question
 * left blank goes as `selected: []`, `other: null`, its notes, `dismissed: false`: not answered.
 * `images`: each question's ready images, sent with its answer (never with a dismissed question).
 */
export function toAnswer(drafts: readonly QuestionDraft[], images: readonly (readonly AttachmentId[])[] = []): CardAnswer {
  const answers: QuestionAnswer[] = drafts.map((d, index) => {
    if (d.dismissed) return { index, selected: [], other: null, notes: null, dismissed: true };
    const other = d.otherOn && d.otherText.trim() !== "" ? d.otherText.trim() : null;
    const notes = d.notes.trim() !== "" ? d.notes.trim() : null;
    const attachments = images[index] ?? [];
    return { index, selected: [...d.selected], other, notes, dismissed: false, ...(attachments.length > 0 ? { attachments: [...attachments] } : {}) };
  });
  return { kind: "question", answers };
}

/** One question's answer on a settled card: its header (drawn bold) and what was chosen. */
export interface AnswerPart {
  header: string;
  text: string;
}

/** The parts of "Colour Violet · note “…” · Tests dismissed", from a card's outcome. */
export function answerParts(data: QuestionData, answers: readonly QuestionAnswer[]): AnswerPart[] {
  return answers.map((a) => {
    const header = data.questions[a.index]?.header ?? qs("answer.header", { n: a.index + 1 });
    if (a.dismissed) return { header, text: qs("answer.dismissed") };
    const chosen = [...a.selected, ...(a.other !== null ? [qs("answer.other", { text: a.other })] : [])].join(qs("answer.chosenSep"));
    if (chosen === "") return { header, text: a.notes !== null ? qs("answer.noteOnly", { note: a.notes }) : qs("answer.unanswered") };
    return { header, text: a.notes !== null ? qs("answer.note", { chosen, note: a.notes }) : chosen };
  });
}

/** The bracket that opens each closing one. */
const OPENERS: ReadonlyMap<string, string> = new Map([[")", "("], ["]", "["]]);

/**
 * An option's label as drawn beside the Recommended badge: a trailing "(recommended)" (any case,
 * in brackets too) dropped, since the badge says it. The label as written when that is all of it,
 * and the value sent stays the label as written.
 */
export function shownLabel(label: string, badged: boolean): string {
  if (!badged) return label;
  const text = label.trimEnd();
  const open = OPENERS.get(text.at(-1) ?? "");
  const at = open === undefined ? -1 : text.lastIndexOf(open);
  if (at < 0 || text.slice(at + 1, -1).trim().toLowerCase() !== "recommended") return label;
  const cut = text.slice(0, at).trimEnd();
  return cut === "" ? label : cut;
}

/** The same as plain text, for a label or a screen reader. */
export function describeAnswers(data: QuestionData, answers: readonly QuestionAnswer[]): string {
  return answerParts(data, answers)
    .map((p) => qs("answer.line", { header: p.header, text: p.text }))
    .join(qs("answer.sep"));
}
