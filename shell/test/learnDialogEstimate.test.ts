// @vitest-environment jsdom
// The Learn confirmation's cost estimate (ui/dock/LearnDialog.tsx): an answer for a model the
// person has since changed away from, landing after the newer one, is dropped.

import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { LearnEstimate } from "@bindings/LearnEstimate";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const fakes = vi.hoisted(() => ({
  answers: new Map<string, (e: LearnEstimate) => void>(),
}));

vi.mock("../src/state/learn", () => {
  const [request, setRequest] = createSignal<{ rows: { id: string; title: string }[] } | null>(null);
  return {
    learnRequest: request,
    openLearn: (rows: { id: string; title: string }[]) => { setRequest({ rows }); },
    closeLearn: () => { setRequest(null); },
    startLearning: () => Promise.resolve(),
    estimateLearning: (_r: unknown, choice?: ChoicePatch) => new Promise<LearnEstimate>((resolve) => { fakes.answers.set(choice?.model ?? "default", resolve); }),
  };
});
vi.mock("../src/state/choices", () => ({
  choices: { options: { providers: [{ id: "p", label: "P", models: [{ id: "a", label: "A" }, { id: "b", label: "B" }] }] } },
}));

const { LearnDialog } = await import("../src/ui/dock/LearnDialog");
const { openLearn } = await import("../src/state/learn");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  // jsdom's <dialog> may lack the modal calls: a plain open is enough here.
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const flush = async () => { for (let i = 0; i < 3; i++) await new Promise((r) => setTimeout(r, 0)); };
const estimate = (model: string): LearnEstimate => ({ provider: "p", model, tokens: 1000, costUsd: null });

describe("the Learn cost estimate", () => {
  it("shows the last model's, not a slower answer for an earlier one", async () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(LearnDialog, {}), host);
    openLearn([{ id: "c1", title: "T" }] as never);
    await flush();
    const select = document.querySelector<HTMLSelectElement>('[data-field="learn-model"]');
    if (!select) throw new Error("no model select");
    for (const value of ["p/a", "p/b"]) {
      select.value = value;
      select.dispatchEvent(new Event("change", { bubbles: true }));
      await flush();
    }
    fakes.answers.get("b")?.(estimate("b"));
    await flush();
    fakes.answers.get("a")?.(estimate("a"));
    await flush();
    expect(document.querySelector("[data-estimate]")?.textContent).toContain("on b");
  });
});
