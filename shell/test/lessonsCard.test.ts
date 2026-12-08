// @vitest-environment jsdom
// The `lessons` card's reply box: a typed reply goes to the teacher as the lesson's `comment`, a blank
// one does not, typing never sends, and the answered card shows what the person replied.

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
