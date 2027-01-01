// @vitest-environment jsdom
// What the person typed or set in a waiting card comes back after a conversation switch or a
// reload (ui/cards/keptCards.ts): the Ask card's half answer, the Lessons card's choices and
// replies, a decline's reason; checked against the card when read back, gone once the card is
// settled, and nothing of a secret conversation in storage. Never the answer itself.

import type { Card } from "@bindings/Card";
import { createComponent, createSignal, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const answerCard = vi.hoisted(() => vi.fn<(id: string, answer: unknown) => Promise<void>>(() => Promise.resolve()));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), answerCard }));

import { markSecret } from "../src/state/secretConversation";
import { CardView } from "../src/ui/cards/CardView";
import {
  addPluginDeclined, cardKey, declineReasons, forgetCardDrafts, keptDecline, keptLessonsDraft, keptQuestionDrafts, lessonsDrafts,
  linkAuths, questionDrafts, readLessonsDraft, readQuestionDrafts,
} from "../src/ui/cards/keptCards";

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
beforeEach(() => { localStorage.clear(); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; answerCard.mockClear(); vi.useRealTimers(); });

let n = 0;
/** A conversation id of its own per test: kept state never crosses tests. */
const fresh = () => `c_${String(++n)}`;

function card(conversation: string, kind: string, data: unknown, over: Record<string, unknown> = {}): Card {
  return { id: "k1", conversationId: conversation, owner: "papote", toolCallId: null, turnId: "t", createdAt: 0, settledAt: null, kind, status: "pending", data, outcome: null, fallback: "", ...over } as unknown as Card;
}

const QUESTION = { questions: [{ header: "Colour", question: "Which?", multiSelect: false, options: [{ label: "Red", description: "", preview: null }, { label: "Blue", description: "", preview: null }] }] };
const lesson = (i: number) => ({ finding: `f${String(i)}`, source: { conversation: "c", message: "m" }, target: ".papote/instructions.md", old: "", new: `rule ${String(i)}` });
const LESSONS = { title: "Lessons", lessons: [lesson(1), lesson(2)] };

/** Draws `c` in a switchable slot: `shown(false)` takes it off, as a conversation switch does. */
function mount(c: Card) {
  const [current, setCurrent] = createSignal<Card | null>(c);
  const host = document.createElement("div");
  document.body.append(host);
  // An accessor, so the slot is drawn again (a new card view) each time it changes.
  const slot = () => {
    const now = current();
    return now === null ? null : createComponent(CardView, { card: now, settings: null, workspace: null });
  };
  dispose = render(() => slot as unknown as JSX.Element, host);
  return { host, set: setCurrent };
}

function type(el: HTMLInputElement | HTMLTextAreaElement, value: string): void {
  el.value = value;
  el.dispatchEvent(new InputEvent("input", { bubbles: true }));
}

describe("the Ask card's half answer", () => {
  it("comes back after the card was taken off, and goes once the card is answered", () => {
    vi.useFakeTimers();
    const conv = fresh();
    const c = card(conv, "question", QUESTION);
    const first = mount(c);
    first.host.querySelector<HTMLInputElement>('input[type="radio"][value="Blue"]')?.click();
    const notes = first.host.querySelector<HTMLTextAreaElement>('textarea[aria-label^="Additional notes"]');
    if (!notes) throw new Error("notes missing");
    type(notes, "bright");
    vi.runAllTimers();
    expect(localStorage.getItem(`papote.ui.dock.card.question:${conv}/k1`)).toContain("bright");
    first.set(null);
    first.set(c);
    expect(first.host.querySelector<HTMLInputElement>('input[type="radio"][value="Blue"]')?.checked).toBe(true);
    expect(first.host.querySelector<HTMLTextAreaElement>('textarea[aria-label^="Additional notes"]')?.value).toBe("bright");
    first.set({ ...c, status: "answered", outcome: { answers: [] } } as unknown as Card);
    expect(questionDrafts.get(cardKey({ conversationId: conv, id: "k1" }))).toBeNull();
    expect(localStorage.length).toBe(0);
  });

  it("is read back only when it fits the card: one per question, choices among its options", () => {
    const key = `${fresh()}/k1`;
    const draft = { selected: ["Blue", "Gone"], otherOn: false, otherText: "", notes: "n", dismissed: false };
    questionDrafts.set(key, [draft]);
    expect(keptQuestionDrafts(key, [["Red", "Blue"]])).toEqual([{ ...draft, selected: ["Blue"] }]);
    expect(keptQuestionDrafts(key, [["Red"], ["Blue"]])).toBeNull();
    expect(readQuestionDrafts([{ ...draft, otherOn: "yes" }])).toBeUndefined();
    expect(readQuestionDrafts("x")).toBeUndefined();
  });

  it("keeps nothing of a secret conversation in storage", () => {
    vi.useFakeTimers();
    const conv = fresh();
    markSecret(conv);
    const { host } = mount(card(conv, "question", QUESTION));
    const notes = host.querySelector<HTMLTextAreaElement>('textarea[aria-label^="Additional notes"]');
    if (!notes) throw new Error("notes missing");
    type(notes, "psst");
    vi.runAllTimers();
    expect(localStorage.length).toBe(0);
  });
});

describe("the Lessons card's half answer", () => {
  it("keeps each lesson's choice and reply across a switch", () => {
    const c = card(fresh(), "lessons", LESSONS);
    const { host, set } = mount(c);
    host.querySelector<HTMLButtonElement>('[data-lesson="0"] [data-action="apply"]')?.click();
    const reply = host.querySelector<HTMLTextAreaElement>(`textarea[aria-label="Lesson 2's reply"]`);
    if (!reply) throw new Error("reply missing");
    type(reply, "narrow it");
    set(null);
    set(c);
    expect(host.querySelector('[data-lesson="0"]')?.getAttribute("data-choice")).toBe("apply");
    expect(host.querySelector<HTMLTextAreaElement>(`textarea[aria-label="Lesson 2's reply"]`)?.value).toBe("narrow it");
    expect(answerCard).not.toHaveBeenCalled();
  });

  it("is read back only with one entry per lesson and known choices", () => {
    const key = `${fresh()}/k1`;
    lessonsDrafts.set(key, { choices: ["apply", null], texts: [null, "x"], comments: ["", ""], editing: 5 });
    expect(keptLessonsDraft(key, 2)).toEqual({ choices: ["apply", null], texts: [null, "x"], comments: ["", ""], editing: null });
    expect(keptLessonsDraft(key, 3)).toBeNull();
    expect(readLessonsDraft({ choices: ["maybe"], texts: [null], comments: [""], editing: null })).toBeUndefined();
    expect(readLessonsDraft({ choices: [], texts: [], comments: [], editing: -1 })).toBeUndefined();
  });
});

describe("a decline's reason", () => {
  it("is kept while its field is open, and closing it (a cancel) forgets it", () => {
    const key = `${fresh()}/k1`;
    const [conversationId, id] = key.split("/");
    const d = keptDecline({ card: { conversationId: conversationId ?? "", id: id ?? "" } });
    expect(d.declining()).toBe(false);
    d.setDeclining(true);
    d.setReason("not now");
    d.setDeclining(true);
    expect([d.declining(), d.reason()]).toEqual([true, "not now"]);
    d.setDeclining(false);
    expect([d.declining(), declineReasons.get(key)]).toEqual([false, null]);
  });

  it("goes with every other draft of the card once it is settled", () => {
    const key = `${fresh()}/k1`;
    declineReasons.set(key, "why");
    addPluginDeclined.set(key, { p: ["network:x"] });
    linkAuths.set(key, "bearer");
    forgetCardDrafts(key);
    expect([declineReasons.get(key), addPluginDeclined.get(key), linkAuths.get(key)]).toEqual([null, null, null]);
  });
});
