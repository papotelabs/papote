// @vitest-environment jsdom
// The `lessons` card's reply box: a typed reply goes to the teacher as the lesson's `comment`, a blank
// one does not, typing never sends, and the answered card shows what the person replied. With a reply
// in the box, the lesson's Skip is Send (`discuss`): never sent without its reply, the person's edit
// going with it as their draft, and shown as "Sent to the teacher" once answered.

import type { Card } from "@bindings/Card";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const answerCard = vi.hoisted(() => vi.fn<(id: string, answer: unknown) => Promise<void>>(() => Promise.resolve()));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), answerCard }));

import { LessonsCard } from "../src/ui/cards/LessonsCard";

const lesson = (n: number) => ({
  finding: `finding ${String(n)}`,
  source: { conversation: "c", message: `m${String(n)}` },
  target: ".papote/instructions.md",
  old: "",
  new: `rule ${String(n)}`,
});

function card(over: Record<string, unknown> = {}): Card {
  return { id: "k1", owner: "core", kind: "lessons", status: "pending", data: { title: "Lessons", lessons: [lesson(1), lesson(2)] }, outcome: null, fallback: "", ...over } as unknown as Card;
}

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; answerCard.mockClear(); });

function mount(c: Card): HTMLElement {
  const lessons = c as Extract<Card, { kind: "lessons" }>;
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(LessonsCard, { card: lessons, workspace: null }), host);
  return host;
}

function type(box: HTMLTextAreaElement, value: string): void {
  box.value = value;
  box.dispatchEvent(new InputEvent("input", { bubbles: true }));
}

const press = (host: HTMLElement, i: number, action: string) =>
  host.querySelector<HTMLButtonElement>(`[data-lesson="${String(i)}"] [data-action="${action}"]`)?.click();

describe("the lessons card's reply box", () => {
  it("sends a typed reply as `comment`, leaves a blank one out, and never sends while typing", () => {
    const host = mount(card());
    const first = host.querySelector<HTMLTextAreaElement>(`textarea[aria-label="Lesson 1's reply"]`);
    const second = host.querySelector<HTMLTextAreaElement>(`textarea[aria-label="Lesson 2's reply"]`);
    expect(first?.placeholder).toBe("Reply to the teacher (optional)");
    if (!first || !second) throw new Error("reply boxes missing");
    type(first, "  too broad, narrow it  ");
    type(second, "   ");
    expect(answerCard).not.toHaveBeenCalled();
    press(host, 0, "apply");
    expect(answerCard).not.toHaveBeenCalled();
    press(host, 1, "skip");
    expect(answerCard).toHaveBeenCalledTimes(1);
    expect(answerCard).toHaveBeenCalledWith("k1", {
      kind: "lessons",
      lessons: [{ choice: "apply", comment: "too broad, narrow it" }, { choice: "skip" }],
    });
  });

  it("sends the replies with Skip all too", () => {
    const host = mount(card());
    const first = host.querySelector<HTMLTextAreaElement>(`textarea[aria-label="Lesson 1's reply"]`);
    if (!first) throw new Error("reply box missing");
    type(first, "not now");
    host.querySelector<HTMLButtonElement>('[data-action="skip-all"]')?.click();
    expect(answerCard).toHaveBeenCalledWith("k1", { kind: "lessons", lessons: [{ choice: "skip", comment: "not now" }, { choice: "skip" }] });
  });

  it("shows the reply in the answered card", () => {
    const host = mount(card({
      status: "answered",
      outcome: { kind: "lessons", lessons: [{ result: "applied", comment: "thanks" }, { result: "skipped" }] },
    }));
    const notes = host.querySelectorAll("[data-comment]");
    expect(notes).toHaveLength(1);
    expect(notes[0]?.textContent).toBe("You replied: thanks");
    expect(host.querySelector('[data-lesson="1"] [data-comment]')).toBeNull();
  });
});

describe("sending a lesson back to the teacher", () => {
  const box = (host: HTMLElement, label: string): HTMLTextAreaElement => {
    const found = host.querySelector<HTMLTextAreaElement>(`textarea[aria-label="${label}"]`);
    if (!found) throw new Error(`${label} missing`);
    return found;
  };
  const button = (host: HTMLElement, i: number, action: string) =>
    host.querySelector<HTMLButtonElement>(`[data-lesson="${String(i)}"] [data-action="${action}"]`);
  const chosen = (host: HTMLElement, i: number) => host.querySelector(`[data-lesson="${String(i)}"] [data-chosen]`)?.textContent;

  it("turns Skip into Send while the lesson's reply box holds a reply, and sends `discuss` with it", () => {
    const host = mount(card());
    expect(button(host, 0, "skip")?.textContent.trim()).toBe("Skip");
    expect(button(host, 0, "discuss")).toBeNull();
    type(box(host, "Lesson 1's reply"), "   ");
    expect(button(host, 0, "discuss")).toBeNull();
    type(box(host, "Lesson 1's reply"), " why this file? ");
    expect(button(host, 0, "skip")).toBeNull();
    expect(button(host, 0, "discuss")?.textContent.trim()).toBe("Send");
    expect(button(host, 0, "discuss")?.getAttribute("aria-pressed")).toBe("false");
    expect(button(host, 1, "skip")?.textContent.trim()).toBe("Skip");
    press(host, 0, "discuss");
    expect(chosen(host, 0)).toBe("Will be sent to the teacher");
    expect(button(host, 0, "discuss")?.getAttribute("aria-pressed")).toBe("true");
    expect(host.querySelector('[data-lesson="0"]')?.getAttribute("data-choice")).toBe("discuss");
    expect(answerCard).not.toHaveBeenCalled();
    press(host, 1, "apply");
    expect(answerCard).toHaveBeenCalledTimes(1);
    expect(answerCard).toHaveBeenCalledWith("k1", {
      kind: "lessons",
      lessons: [{ choice: "discuss", comment: "why this file?" }, { choice: "apply" }],
    });
  });

  it("sends the reply as it is at the last click, typed after Send was chosen", () => {
    const host = mount(card());
    type(box(host, "Lesson 1's reply"), "first words");
    press(host, 0, "discuss");
    type(box(host, "Lesson 1's reply"), "better words");
    expect(chosen(host, 0)).toBe("Will be sent to the teacher");
    type(box(host, "Lesson 2's reply"), "and this one");
    press(host, 1, "discuss");
    expect(answerCard).toHaveBeenCalledWith("k1", {
      kind: "lessons",
      lessons: [{ choice: "discuss", comment: "better words" }, { choice: "discuss", comment: "and this one" }],
    });
  });

  it("takes the choice back when the reply is cleared, so `discuss` never goes without a comment", () => {
    const host = mount(card());
    type(box(host, "Lesson 1's reply"), "explain");
    press(host, 0, "discuss");
    type(box(host, "Lesson 1's reply"), "  ");
    expect(chosen(host, 0)).toBeUndefined();
    expect(host.querySelector('[data-lesson="0"]')?.getAttribute("data-choice")).toBe("none");
    expect(button(host, 0, "skip")?.getAttribute("aria-pressed")).toBe("false");
    // Lesson 1 has no choice again: the other lesson's click does not send the card.
    press(host, 1, "apply");
    expect(answerCard).not.toHaveBeenCalled();
    press(host, 0, "skip");
    expect(answerCard).toHaveBeenCalledTimes(1);
    expect(answerCard).toHaveBeenCalledWith("k1", { kind: "lessons", lessons: [{ choice: "skip" }, { choice: "apply" }] });
  });

  it("sends the person's edit as their draft with `discuss`, never with a skip", () => {
    const host = mount(card());
    press(host, 0, "edit");
    type(box(host, "Lesson 1's text"), "my rule 1");
    press(host, 1, "edit");
    type(box(host, "Lesson 2's text"), "my rule 2");
    type(box(host, "Lesson 1's reply"), "more like this");
    press(host, 0, "discuss");
    press(host, 1, "skip");
    expect(answerCard).toHaveBeenCalledWith("k1", {
      kind: "lessons",
      lessons: [{ choice: "discuss", text: "my rule 1", comment: "more like this" }, { choice: "skip" }],
    });
  });

  it("keeps a chosen Send with Apply all", () => {
    const host = mount(card());
    type(box(host, "Lesson 1's reply"), "explain");
    press(host, 0, "discuss");
    host.querySelector<HTMLButtonElement>('[data-action="apply-all"]')?.click();
    expect(answerCard).toHaveBeenCalledWith("k1", {
      kind: "lessons",
      lessons: [{ choice: "discuss", comment: "explain" }, { choice: "apply" }],
    });
  });

  it("skips a chosen Send with Skip all, its reply going as a comment", () => {
    const host = mount(card());
    type(box(host, "Lesson 1's reply"), "explain");
    press(host, 0, "discuss");
    host.querySelector<HTMLButtonElement>('[data-action="skip-all"]')?.click();
    expect(answerCard).toHaveBeenCalledWith("k1", {
      kind: "lessons",
      lessons: [{ choice: "skip", comment: "explain" }, { choice: "skip" }],
    });
  });

  it("shows a discussed lesson as sent to the teacher: nothing written, the draft, the reply, the count", () => {
    const three = { title: "Lessons", lessons: [lesson(1), lesson(2), lesson(3)] };
    const host = mount(card({
      status: "answered",
      data: three,
      outcome: {
        kind: "lessons",
        lessons: [{ result: "applied" }, { result: "discussed", text: "my rule 2", comment: "more like this" }, { result: "skipped" }],
      },
    }));
    const row = host.querySelector('[data-lesson="1"]');
    expect(row?.getAttribute("data-result")).toBe("discussed");
    expect(row?.className).not.toContain("opacity-60");
    expect(row?.textContent).toContain("Sent to the teacher");
    expect(row?.textContent).toContain("Nothing was written.");
    expect(row?.querySelector("[data-draft]")?.textContent).toBe("Your draft:");
    expect(row?.querySelector("[data-diff]")?.textContent).toBe("+ my rule 2");
    expect(row?.querySelector("[data-comment]")?.textContent).toBe("You replied: more like this");
    expect(host.querySelector("[data-tally]")?.textContent).toContain("1 applied, 1 sent to the teacher, 1 not.");
  });

  it("draws no diff for a discussed lesson without a draft, and counts as before when none is discussed", () => {
    const host = mount(card({
      status: "answered",
      outcome: { kind: "lessons", lessons: [{ result: "discussed", comment: "why?" }, { result: "discussed", comment: "and this?" }] },
    }));
    expect(host.querySelector("[data-diff]")).toBeNull();
    expect(host.querySelector("[data-draft]")).toBeNull();
    expect(host.querySelector("[data-tally]")?.textContent).toBe("0 applied, 2 sent to the teacher, 0 not.");
    dispose?.();
    const plain = mount(card({
      status: "answered",
      outcome: { kind: "lessons", lessons: [{ result: "applied" }, { result: "skipped" }] },
    }));
    expect(plain.querySelector("[data-tally]")?.textContent).toMatch(/^1 applied, 1 not\. /);
  });
});

describe("the lesson's source link", () => {
  it("leaves a Ctrl or middle click to the browser, and opens the message on a plain one", () => {
    const host = mount(card());
    const link = host.querySelector<HTMLAnchorElement>("[data-source]");
    if (!link) throw new Error("source link missing");
    const click = (init: MouseEventInit) => {
      const e = new MouseEvent("click", { bubbles: true, cancelable: true, ...init });
      link.dispatchEvent(e);
      return e.defaultPrevented;
    };
    expect(click({ ctrlKey: true })).toBe(false);
    expect(click({ button: 1 })).toBe(false);
    expect(click({})).toBe(true);
  });
});
