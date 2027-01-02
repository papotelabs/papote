// What the person typed or set in a waiting card before answering it (state/kept.ts): kept under
// the card's conversation and the card (`<conversation>/<card>`), so a conversation switch or a
// reload finds the card as it was left. Never the answer itself, a type-to-confirm text or anything
// secret; a secret conversation keeps all of it in memory alone (the `conversation` scope). Each
// is forgotten once the card is no longer pending (`forgetCardDrafts`), or with its conversation.

import type { LessonChoice } from "@bindings/LessonChoice";
import type { LinkAuth } from "@bindings/LinkAuth";
import { createEffect } from "solid-js";
import { isRecord } from "../../api/patch";
import { keptStore, type KeptStore } from "../../state/kept";
import type { QuestionDraft } from "../../state/questionForm";

/** The id a card's kept state has: its conversation first, so it is pruned and guarded with it. */
export function cardKey(card: { conversationId: string; id: string }): string {
  return `${card.conversationId}/${card.id}`;
}

const TEXT_MAX = 20_000;
const text = (v: unknown): v is string => typeof v === "string" && v.length <= TEXT_MAX;

function readQuestionDraft(v: unknown): QuestionDraft | undefined {
  if (!isRecord(v)) return undefined;
  const { selected, otherOn, otherText, notes, dismissed } = v;
  if (!Array.isArray(selected) || !selected.every(text)) return undefined;
  if (typeof otherOn !== "boolean" || typeof dismissed !== "boolean" || !text(otherText) || !text(notes)) return undefined;
  return { selected: [...selected], otherOn, otherText, notes, dismissed };
}

/** Each question's draft, as kept; whether it still fits the card is checked at use ({@link keptQuestionDrafts}). */
export function readQuestionDrafts(v: unknown): QuestionDraft[] | undefined {
  if (!Array.isArray(v)) return undefined;
  const drafts = v.map(readQuestionDraft);
  return drafts.every((d): d is QuestionDraft => d !== undefined) ? drafts : undefined;
}

/** The Ask card's half answer: the options ticked, "Other" and its text, the notes, the questions dismissed. */
export const questionDrafts = keptStore<QuestionDraft[] | null>("dock.card.question", null, readQuestionDrafts, { scope: "conversation", draft: true });

/**
 * The kept drafts of a card of `labels` (each question's option labels), when they fit it: one
 * per question, choices among its options only; else null (start blank).
 */
export function keptQuestionDrafts(key: string, labels: readonly (readonly string[])[]): QuestionDraft[] | null {
  const kept = questionDrafts.get(key);
  if (kept?.length !== labels.length) return null;
  return kept.map((d, i) => ({ ...d, selected: d.selected.filter((l) => labels[i]?.includes(l) === true) }));
}

/** The Lessons card's half answer: each lesson's choice, its edited text, its reply, the lesson being edited. */
export interface LessonsDraft {
  choices: (LessonChoice | null)[];
  texts: (string | null)[];
  comments: string[];
  editing: number | null;
}

const LESSON_CHOICES: readonly LessonChoice[] = ["apply", "skip", "discuss"];

export function readLessonsDraft(v: unknown): LessonsDraft | undefined {
  if (!isRecord(v)) return undefined;
  const { choices, texts, comments, editing } = v;
  if (!Array.isArray(choices) || !Array.isArray(texts) || !Array.isArray(comments)) return undefined;
  const isChoice = (c: unknown): c is LessonChoice | null => c === null || LESSON_CHOICES.some((k) => k === c);
  const isText = (t: unknown): t is string | null => t === null || text(t);
  if (!choices.every(isChoice) || !texts.every(isText) || !comments.every(text)) return undefined;
  if (editing !== null && !(typeof editing === "number" && Number.isInteger(editing) && editing >= 0)) return undefined;
  return { choices, texts, comments, editing };
}

export const lessonsDrafts = keptStore<LessonsDraft | null>("dock.card.lessons", null, readLessonsDraft, { scope: "conversation", draft: true });

/** The kept draft of a card of `count` lessons, when it has one entry per lesson; else null. */
export function keptLessonsDraft(key: string, count: number): LessonsDraft | null {
  const d = lessonsDrafts.get(key);
  if (d === null || d.choices.length !== count || d.texts.length !== count || d.comments.length !== count) return null;
  return { ...d, editing: d.editing !== null && d.editing < count ? d.editing : null };
}

/** A decline's reason being typed: null when its field is closed, the text (maybe empty) while open. */
export const declineReasons = keptStore<string | null>(
  "dock.card.decline",
  null,
  (v) => (v === null || (typeof v === "string" && v.length <= 1000) ? v : undefined),
  { scope: "conversation", draft: true },
);

/** A card's decline field, open or not and its reason, kept; closing it (a cancel) forgets the reason. Pass the component's props. */
export function keptDecline(props: { card: { conversationId: string; id: string } }) {
  const key = () => cardKey(props.card);
  return {
    declining: () => declineReasons.get(key()) !== null,
    setDeclining: (open: boolean) => {
      if (!open) declineReasons.forget(key());
      else if (declineReasons.get(key()) === null) declineReasons.set(key(), "");
    },
    reason: () => declineReasons.get(key()) ?? "",
    setReason: (reason: string) => { declineReasons.set(key(), reason); },
  };
}

/** The add-plugin card's items left unticked, by plugin; null: its defaults. Checked against the card at use. */
export const addPluginDeclined = keptStore<Record<string, string[]> | null>(
  "dock.card.addPlugin",
  null,
  (v) => {
    if (!isRecord(v)) return undefined;
    const entries = Object.entries(v);
    return entries.every(([, items]) => Array.isArray(items) && items.every(text)) ? (v as Record<string, string[]>) : undefined;
  },
  { scope: "conversation" },
);

const AUTHS: readonly LinkAuth[] = ["none", "bearer", "header", "oauth"];

/** The link-mcp card's sign-in kind as picked (never a header name, token or secret); null: the card's. */
export const linkAuths = keptStore<LinkAuth | null>(
  "dock.card.linkAuth",
  null,
  (v) => AUTHS.find((a) => a === v),
  { scope: "conversation" },
);

/** Every kept draft of a card. */
const CARD_STORES: readonly KeptStore<unknown>[] = [questionDrafts, lessonsDrafts, declineReasons, addPluginDeclined, linkAuths];

/** Forgets a card's kept drafts: it was answered, declined or expired. */
export function forgetCardDrafts(key: string): void {
  for (const store of CARD_STORES) store.forget(key);
}

/** Call in a card's component with its props: once the card is no longer pending, its drafts go. */
export function forgetWhenSettled(props: { card: { conversationId: string; id: string; status: string | null } }): void {
  createEffect(() => {
    const c = props.card;
    if (c.status !== null && c.status !== "pending") forgetCardDrafts(cardKey(c));
  });
}
