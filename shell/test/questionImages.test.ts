// @vitest-environment jsdom
// Images pasted or dropped into a question card: the state that keeps them per question under the
// card's limit (state/questionImages.ts), the answer that carries them (state/questionForm.ts), and
// the card drawn (ui/cards/QuestionCard.tsx): paste, drop, remove, Submit, a refused answer, and the
// settled line.

import type { AttachmentAddParams } from "@bindings/AttachmentAddParams";
import type { Card } from "@bindings/Card";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { Decoded, ImageCodec } from "../src/state/imageCodec";
import { LIMITS, WORDS } from "../src/state/images";
import { canSubmit, emptyDrafts, toAnswer } from "../src/state/questionForm";
import { createQuestionImages, type QuestionImagePorts } from "../src/state/questionImages";

const { added, removed, ports } = vi.hoisted(() => {
  const added: AttachmentAddParams[] = [];
  const removed: string[] = [];
  let n = 0;
  const ports: QuestionImagePorts = {
    codec: {
      decode: () => Promise.resolve({ width: 10, height: 10, encode: () => Promise.resolve(null), close() { /* none */ } } satisfies Decoded),
    } satisfies ImageCodec,
    add(params) {
      added.push(params);
      return Promise.resolve({ attachment: { id: `a_${++n}`, mime: "image/png", width: 10, height: 10, size: 16 } });
    },
    remove(id) {
      removed.push(id);
      return Promise.resolve({});
    },
    errorText: (e) => (e instanceof Error ? e.message : "?"),
  };
  return { added, removed, ports };
});

const answerCard = vi.hoisted(() => vi.fn<(id: string, answer: unknown) => Promise<void>>(() => Promise.resolve()));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), answerCard }));
vi.mock("../src/state/attach", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  imagePorts: ports,
  attachmentCache: { get: () => Promise.resolve({ kind: "ready", src: "data:image/png;base64,AA==" }) },
}));

import { CardView } from "../src/ui/cards/CardView";

const PNG_HEAD = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
function png(): File {
  const b = new Uint8Array(32);
  b.set(PNG_HEAD);
  return new File([b], "shot.png", { type: "image/png" });
}
const text = () => new File(["hello"], "a.txt", { type: "text/plain" });
const flush = async () => { for (let i = 0; i < 8; i++) await new Promise((r) => setTimeout(r, 0)); };

describe("the images of a question card", () => {
  it("keeps each question's images apart and uploads into the card's conversation", async () => {
    const images = createQuestionImages("conv", 2, ports);
    await images.attach(0, [png()], "drop");
    await images.attach(1, [png(), png()], "drop");
    expect(added.every((a) => a.conversation === "conv")).toBe(true);
    expect(images.ready(0)).toHaveLength(1);
    expect(images.ready(1)).toHaveLength(2);
    images.remove(1, images.imagesOf(1)[0]?.key ?? "");
    expect(images.ready(1)).toHaveLength(1);
    expect(removed).toHaveLength(1);
    expect(images.uploading()).toBe(false);
  });

  it("allows at most 8 images across the whole card", async () => {
    const images = createQuestionImages("conv", 2, ports);
    await images.attach(0, Array.from({ length: 6 }, png), "drop");
    await images.attach(1, Array.from({ length: 5 }, png), "drop");
    expect(images.ready(0).length + images.ready(1).length).toBe(LIMITS.perMessage);
    expect(images.noticeOf(1)).toBe(WORDS.tooMany);
  });

  it("says a file that is not an image is refused", async () => {
    const images = createQuestionImages("conv", 1, ports);
    await images.attach(0, [text()], "drop");
    expect(images.noticeOf(0)).toBe(WORDS.notImage);
    expect(images.imagesOf(0)).toHaveLength(0);
  });
});

describe("the answer with images", () => {
  const data = { questions: [{ header: "A", question: "?", multiSelect: false, options: [] }] };
  it("takes an image alone as an answer, and sends its ids", () => {
    const drafts = emptyDrafts(data);
    expect(canSubmit(drafts)).toBe(false);
    expect(canSubmit(drafts, [["a_1"]])).toBe(true);
    expect(toAnswer(drafts, [["a_1"]])).toEqual({
      kind: "question",
      answers: [{ index: 0, selected: [], other: null, notes: null, dismissed: false, attachments: ["a_1"] }],
    });
  });
  it("leaves `attachments` out without images, and never sends them with a dismissed question", () => {
    const drafts = emptyDrafts(data);
    expect(toAnswer(drafts)).toEqual({ kind: "question", answers: [{ index: 0, selected: [], other: null, notes: null, dismissed: false }] });
    const dismissed = drafts.map((d) => ({ ...d, dismissed: true }));
    expect(toAnswer(dismissed, [["a_1"]])).toEqual({ kind: "question", answers: [{ index: 0, selected: [], other: null, notes: null, dismissed: true }] });
  });
});

function questionCard(over: Record<string, unknown> = {}): Card {
  return {
    id: "q1",
    conversationId: "conv",
    owner: "papote",
    toolCallId: null,
    turnId: "t",
    createdAt: 0,
    settledAt: null,
    kind: "question",
    status: "pending",
    data: { questions: [{ header: "Shot", question: "Which?", multiSelect: false, options: [{ label: "Yes", description: "", preview: null }] }] },
    outcome: null,
    fallback: "Which?",
    ...over,
  } as unknown as Card;
}

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; answerCard.mockClear(); });

function mount(card: Card): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(CardView, { card, settings: null, workspace: null }), host);
  return host;
}

function paste(el: Element, files: File[], plain = ""): Event {
  const e = new Event("paste", { bubbles: true, cancelable: true });
  Object.defineProperty(e, "clipboardData", { value: { files, getData: () => plain, items: [] } });
  el.dispatchEvent(e);
  return e;
}

describe("a question card drawn", () => {
  const find = (host: HTMLElement, selector: string): HTMLElement => {
    const el = host.querySelector<HTMLElement>(selector);
    if (!el) throw new Error(`not drawn: ${selector}`);
    return el;
  };
  const notes = (host: HTMLElement) => find(host, 'textarea[aria-label^="Additional notes"]');
  const submit = (host: HTMLElement) => {
    const el = find(host, '[data-action="submit-answer"]');
    if (!(el instanceof HTMLButtonElement)) throw new Error("Submit is not a button");
    return el;
  };

  it("takes a pasted image in the notes, shows its thumbnail and answers with it", async () => {
    const host = mount(questionCard());
    expect(submit(host).disabled).toBe(true);
    const e = paste(notes(host), [png()]);
    expect(e.defaultPrevented).toBe(true);
    await flush();
    expect(host.querySelectorAll("[data-draft-image]")).toHaveLength(1);
    expect(submit(host).disabled).toBe(false);
    submit(host).click();
    await flush();
    expect(answerCard).toHaveBeenCalledWith("q1", {
      kind: "question",
      answers: [{ index: 0, selected: [], other: null, notes: null, dismissed: false, attachments: [expect.stringMatching(/^a_/)] }],
    });
  });

  it("takes an image pasted in the Other field, and removes it with its ✕", async () => {
    const host = mount(questionCard());
    paste(find(host, 'input[aria-label^="Other answer"]'), [png()]);
    await flush();
    host.querySelector<HTMLButtonElement>('[data-action="remove-image"]')?.click();
    await flush();
    expect(host.querySelectorAll("[data-draft-image]")).toHaveLength(0);
    expect(submit(host).disabled).toBe(true);
  });

  it("leaves a plain text paste to the box", () => {
    const host = mount(questionCard());
    const e = paste(notes(host), [], "just text");
    expect(e.defaultPrevented).toBe(false);
  });

  it("says a dropped file that is not an image is refused", async () => {
    const host = mount(questionCard());
    const fieldset = find(host, "fieldset");
    const drop = new Event("drop", { bubbles: true, cancelable: true });
    Object.defineProperty(drop, "dataTransfer", { value: { types: ["Files"], files: [text()] } });
    fieldset.dispatchEvent(drop);
    await flush();
    expect(host.querySelector("[data-image-notice]")?.textContent).toBe(WORDS.notImage);
  });

  it("stays pending and shows the error when the answer is refused", async () => {
    answerCard.mockImplementationOnce(() => Promise.reject(new Error("invalid: too many images")));
    const host = mount(questionCard());
    paste(notes(host), [png()]);
    await flush();
    submit(host).click();
    await flush();
    expect(host.querySelector('[role="alert"]')?.textContent).toContain("too many images");
    expect(submit(host).disabled).toBe(false);
  });

  it("shows the images an answered card holds, read-only", async () => {
    const host = mount(questionCard({
      status: "answered",
      outcome: { answers: [{ index: 0, selected: ["Yes"], other: null, notes: null, dismissed: false, attachments: ["a_9"] }] },
    }));
    await flush();
    expect(host.querySelector('[data-answer-image="a_9"]')).not.toBeNull();
    expect(host.querySelector('[data-answer-images] button, [data-action="remove-image"]')).toBeNull();
  });
});
