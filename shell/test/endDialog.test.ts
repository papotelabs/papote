// @vitest-environment jsdom
// The end dialog (ui/dock/EndDialog.tsx): it asks the plan, draws its summary, blockers and
// fields, asks again when a choice or a tick changes, ends through `conversation.end` with the
// values, says a refusal inline; opened from a card it answers that card and its Cancel declines
// the card `cancelled`.

import type { EndPlan } from "@bindings/EndPlan";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";

const fakes = vi.hoisted(() => ({
  request: vi.fn<(method: string, params: Record<string, unknown>) => Promise<unknown>>(),
  answerCard: vi.fn<(card: string, answer: unknown) => Promise<void>>(() => Promise.resolve()),
  /** The open conversation as the shell reads it (undefined: not known yet). */
  conversation: { set: (data: unknown): void => { void Promise.resolve(data); } },
}));
vi.mock("../src/state/client", async (importOriginal) => {
  const { createSignal } = await import("solid-js");
  const [data, setData] = createSignal<unknown>(undefined);
  fakes.conversation.set = setData;
  return {
    ...(await importOriginal<object>()),
    answerCard: fakes.answerCard,
    useConversation: () => () => ({ status: "ready", error: null, errorCode: null, data: data() }),
  };
});

const { EndDialog } = await import("../src/ui/dock/EndDialog");
const { openEnd, endRequest, closeEnd } = await import("../src/state/conversationEnd");
const { connection } = await import("../src/state/client");
vi.spyOn(connection, "request").mockImplementation(((method: string, params: Record<string, unknown>) => fakes.request(method, params)));

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});

let dispose: (() => void) | undefined;
afterEach(() => {
  closeEnd();
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  fakes.request.mockReset();
  fakes.answerCard.mockClear();
  fakes.conversation.set(undefined);
});

const flush = async () => { for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0)); };
const merge = { id: "merge", title: "End and merge into the current branch", icon: "git-merge" };
const discard = { id: "discard", title: "End and discard", danger: true };

const mergePlan = (over: Partial<EndPlan> = {}): EndPlan => ({
  summary: "**What will happen**: the branch joins `develop`.",
  warnings: [],
  blockers: [],
  options: [
    { id: "how", title: "How", kind: "choice", value: "squash", choices: [{ id: "squash", title: "Squash" }, { id: "rebase", title: "Rebase" }, { id: "merge", title: "Merge commit" }] },
    { id: "message", title: "Commit message", kind: "multiline", value: "Fix the runner" },
  ],
  ...over,
});

function serve(plan: (params: Record<string, unknown>) => EndPlan, end: () => Promise<unknown> = () => Promise.resolve({ conversation: { id: "c" } })) {
  fakes.request.mockImplementation((method, params) => {
    if (method === "conversation.endPlan") return Promise.resolve({ plan: plan(params) });
    if (method === "conversation.end") return end();
    return Promise.reject(new Error(`unexpected ${method}`));
  });
}

async function mount(): Promise<void> {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(EndDialog, {}), host);
  await flush();
}

const q = (selector: string) => document.querySelector<HTMLElement>(selector);
const endButton = () => document.querySelector<HTMLButtonElement>('[data-dialog="end"] [data-action="end"]');
const calls = (method: string) => fakes.request.mock.calls.filter(([m]) => m === method).map(([, p]) => p);

describe("the end dialog", () => {
  it("draws a single-choice option as read-only text and still sends its value", async () => {
    const target = "feature/x 0123456789abcdef0123456789abcdef01234567";
    serve(() => mergePlan({ options: [{ id: "target", title: "Into", kind: "choice", value: target, choices: [{ id: target, title: "feature/x at 0123456" }] }] }));
    await mount();
    openEnd({ conversation: "c", action: merge, card: null });
    await flush();
    const field = q('[data-end-option="target"]');
    expect(field?.querySelector("button, select, [role]")).toBeNull();
    expect(field?.textContent).toBe("Intofeature/x at 0123456");
    endButton()?.click();
    await flush();
    expect(calls("conversation.end")).toEqual([{ conversation: "c", action: "merge", options: { target } }]);
  });

  it("draws nothing for an option of a kind newer than the shell, title included, and still sends its value", async () => {
    const hidden = { id: "base", title: "Base commit", kind: "later" as string as EndPlan["options"][number]["kind"], value: "0123456" };
    serve(() => mergePlan({ options: [hidden, { id: "message", title: "Commit message", kind: "multiline", value: "Fix" }] }));
    await mount();
    openEnd({ conversation: "c", action: merge, card: null });
    await flush();
    expect(q('[data-end-option="message"]')).not.toBeNull();
    expect(q('[data-end-option="base"]')).toBeNull();
    expect(q('[data-dialog="end"]')?.textContent).not.toContain("Base commit");
    endButton()?.click();
    await flush();
    expect(calls("conversation.end")).toEqual([{ conversation: "c", action: "merge", options: { base: "0123456", message: "Fix" } }]);
  });

  it("shows a single-choice value of another form as it is", async () => {
    serve(() => mergePlan({ options: [{ id: "target", title: "Into", kind: "choice", value: "develop", choices: [{ id: "develop", title: "develop" }] }] }));
    await mount();
    openEnd({ conversation: "c", action: merge, card: null });
    await flush();
    expect(q('[data-end-option="target"] [data-end-fixed]')?.textContent).toBe("develop");
  });

  it("asks the plan, draws it, and ends with the values", async () => {
    serve(() => mergePlan());
    await mount();
    openEnd({ conversation: "c", action: merge, card: null });
    await flush();
    expect(calls("conversation.endPlan")).toEqual([{ conversation: "c", action: "merge" }]);
    expect(q("[data-end-summary]")?.textContent).toContain("What will happen");
    expect(q('[data-end-option="how"] [aria-pressed="true"]')?.textContent).toBe("Squash");
    expect(document.querySelector<HTMLTextAreaElement>('[data-end-option="message"] textarea')?.value).toBe("Fix the runner");
    expect(endButton()?.textContent).toBe(merge.title);
    expect(endButton()?.disabled).toBe(false);

    const area = document.querySelector<HTMLTextAreaElement>('[data-end-option="message"] textarea');
    if (area === null) throw new Error("no message field");
    area.value = "Fix the runner restart";
    area.dispatchEvent(new InputEvent("input", { bubbles: true }));
    endButton()?.click();
    await flush();
    expect(calls("conversation.end")).toEqual([{ conversation: "c", action: "merge", options: { how: "squash", message: "Fix the runner restart" } }]);
    expect(endRequest()).toBeNull();
  });

  it("asks the plan again when a choice changes, keeping what was typed", async () => {
    serve((p) => mergePlan({ summary: (p.options as Record<string, string> | undefined)?.how === "rebase" ? "Rebased onto develop" : "Squashed" }));
    await mount();
    openEnd({ conversation: "c", action: merge, card: null });
    await flush();
    const area = document.querySelector<HTMLTextAreaElement>('[data-end-option="message"] textarea');
    if (area === null) throw new Error("no message field");
    area.value = "Mine";
    area.dispatchEvent(new InputEvent("input", { bubbles: true }));
    [...document.querySelectorAll<HTMLButtonElement>('[data-end-option="how"] button')].find((b) => b.textContent === "Rebase")?.click();
    await flush();
    expect(calls("conversation.endPlan").at(-1)).toEqual({ conversation: "c", action: "merge", options: { how: "rebase", message: "Mine" } });
    expect(q("[data-end-summary]")?.textContent).toContain("Rebased onto develop");
    expect(document.querySelector<HTMLTextAreaElement>('[data-end-option="message"] textarea')?.value).toBe("Mine");
  });

  it("keeps its button off for a blocker, and until the required tick is set", async () => {
    serve(() => mergePlan({ blockers: [{ reason: "branch-changed", message: "The branch was switched" }] }));
    await mount();
    openEnd({ conversation: "c", action: merge, card: null });
    await flush();
    expect(q("[data-end-blockers]")?.textContent).toContain("The branch was switched");
    expect(endButton()?.disabled).toBe(true);
    closeEnd();
    await flush();

    serve(() => ({ summary: "Lost: 3 commits", warnings: ["Uncommitted files are lost"], blockers: [], options: [{ id: "understand", title: "I understand this work is lost", kind: "check", value: false, required: true }] }));
    openEnd({ conversation: "c", action: discard, card: null });
    await flush();
    expect(q("[data-end-warnings]")?.textContent).toContain("Uncommitted files are lost");
    expect(endButton()?.disabled).toBe(true);
    document.querySelector<HTMLInputElement>('[data-end-option="understand"] input')?.click();
    await flush();
    expect(endButton()?.disabled).toBe(false);
    expect(endButton()?.getAttribute("data-tone")).toBe("danger");
  });

  it("says a refusal under its buttons and stays open", async () => {
    serve(() => mergePlan(), () => Promise.reject(new RpcFailure({ code: codes.conflict, message: "refused", data: { reason: "conflicts", message: "src/a.rs conflicts with develop" } })));
    await mount();
    openEnd({ conversation: "c", action: merge, card: null });
    await flush();
    endButton()?.click();
    await flush();
    expect(q("[data-end-error]")?.textContent).toBe("src/a.rs conflicts with develop");
    expect(endRequest()).not.toBeNull();
    expect(endButton()?.disabled).toBe(false);
    // An outcome the plugin explains: nothing to investigate.
    expect(q('[data-dialog="end"] [data-action="investigate"]')).toBeNull();
  });

  it("offers Investigate for a call that failed", async () => {
    serve(() => mergePlan(), () => Promise.reject(new RpcFailure({ code: codes.internal, message: "engine: the worktree could not be read" })));
    await mount();
    openEnd({ conversation: "c", action: merge, card: null });
    await flush();
    endButton()?.click();
    await flush();
    expect(q("[data-end-error]")?.textContent).toContain("could not be read");
    expect(q('[data-dialog="end"] [data-action="investigate"]')).not.toBeNull();
  });

  it("keeps the plan's fields in a part that scrolls, the reason and the buttons after it", async () => {
    serve(() => mergePlan(), () => Promise.reject(new RpcFailure({ code: codes.conflict, message: "refused", data: { reason: "conflicts", message: "src/a.rs conflicts" } })));
    await mount();
    openEnd({ conversation: "c", action: merge, card: null });
    await flush();
    endButton()?.click();
    await flush();
    const fields = q("[data-end-fields]");
    expect(fields?.className).toContain("overflow-auto");
    expect(fields?.className).toContain("min-block-0");
    expect(fields?.querySelector('[data-end-option="how"]')).not.toBeNull();
    expect(fields?.contains(q("[data-end-error]") ?? null)).toBe(false);
    expect(fields?.contains(endButton())).toBe(false);
    // The dialog's boxes shrink to its height, so that part scrolls, not the dialog.
    expect(q(".ui-dialog-in")?.className).toContain("min-block-0");
    expect(q(".ui-dialog-body")?.className).toContain("min-block-0");
  });

  // QA: choosing "Merge commit" left the focus on the page's body (the fields were drawn anew for
  // the new plan), and the button, off while that plan was asked, ignored Enter.
  it("keeps the focus on the choice used while the plan is asked again, the button on", async () => {
    let answer: (p: EndPlan) => void = () => undefined;
    fakes.request.mockImplementation((method, params) => {
      if (method === "conversation.end") return Promise.resolve({ conversation: { id: "c" } });
      if (method !== "conversation.endPlan") return Promise.reject(new Error(method));
      if (params.options === undefined) return Promise.resolve({ plan: mergePlan() });
      return new Promise((resolve) => { answer = (p) => { resolve({ plan: p }); }; });
    });
    await mount();
    openEnd({ conversation: "c", action: merge, card: null });
    await flush();
    const choiceOf = (title: string) => [...document.querySelectorAll<HTMLButtonElement>('[data-end-option="how"] button')].find((b) => b.textContent === title);
    const choice = choiceOf("Merge commit");
    choice?.focus();
    choice?.click();
    await flush();
    // Asking: the button stays on.
    expect(endButton()?.disabled).toBe(false);
    expect(endButton()?.hasAttribute("aria-disabled")).toBe(false);
    answer(mergePlan({ summary: "A merge commit joins it" }));
    await flush();
    expect(q("[data-end-summary]")?.textContent).toContain("A merge commit joins it");
    expect(choice?.isConnected).toBe(true);
    expect(document.activeElement).toBe(choice);
  });

  /** A dialog whose first plan answers at once and each later ask waits for `answer` (or `fail`). */
  async function heldAsks() {
    const held: { answer: (p: EndPlan) => void; fail: (e: Error) => void } = { answer: () => undefined, fail: () => undefined };
    fakes.request.mockImplementation((method, params) => {
      if (method === "conversation.end") return Promise.resolve({ conversation: { id: "c" } });
      if (method !== "conversation.endPlan") return Promise.reject(new Error(method));
      if (params.options === undefined) return Promise.resolve({ plan: mergePlan() });
      return new Promise((resolve, reject) => { held.answer = (p) => { resolve({ plan: p }); }; held.fail = reject; });
    });
    await mount();
    openEnd({ conversation: "c", action: merge, card: null });
    await flush();
    [...document.querySelectorAll<HTMLButtonElement>('[data-end-option="how"] button')].find((b) => b.textContent === "Rebase")?.click();
    await flush();
    return held;
  }

  it("runs nothing when the plan a press waited for differs from the one drawn: the new plan drawn, a second press ends", async () => {
    const held = await heldAsks();
    endButton()?.focus();
    endButton()?.click();
    expect(endButton()?.getAttribute("aria-busy")).toBe("true");
    held.answer(mergePlan({ summary: "Rebased", warnings: ["2 commits are rewritten"] }));
    await flush();
    expect(calls("conversation.end")).toEqual([]);
    expect(q("[data-end-warnings]")?.textContent).toContain("2 commits are rewritten");
    expect(endButton()?.disabled).toBe(false);
    expect(document.activeElement).toBe(endButton());
    endButton()?.click();
    await flush();
    expect(calls("conversation.end")).toEqual([{ conversation: "c", action: "merge", options: { how: "rebase", message: "Fix the runner" } }]);
  });

  it("runs a press that waited when the plan came back as drawn", async () => {
    const held = await heldAsks();
    endButton()?.click();
    expect(calls("conversation.end")).toEqual([]);
    held.answer(mergePlan());
    await flush();
    expect(calls("conversation.end")).toEqual([{ conversation: "c", action: "merge", options: { how: "rebase", message: "Fix the runner" } }]);
  });

  it("turns its button off when the plan asked again fails, says so above the fields with Retry, and the press waiting does nothing", async () => {
    const held = await heldAsks();
    endButton()?.click();
    held.fail(new Error("socket closed"));
    await flush();
    expect(calls("conversation.end")).toEqual([]);
    const said = q("[data-end-plan-error]");
    expect(said?.textContent).toContain("socket closed");
    expect(said?.compareDocumentPosition(q("[data-end-fields]") as Node)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    expect(endButton()?.disabled || endButton()?.getAttribute("aria-disabled") === "true").toBe(true);
    said?.querySelector<HTMLButtonElement>('[data-action="retry"]')?.click();
    expect(calls("conversation.endPlan").at(-1)).toEqual({ conversation: "c", action: "merge", options: { how: "rebase", message: "Fix the runner" } });
    held.answer(mergePlan());
    await flush();
    expect(q("[data-end-plan-error]")).toBeNull();
    expect(endButton()?.disabled).toBe(false);
  });

  it("leaves Cancel and ✕ live while a press waits, and never ends once cancelled", async () => {
    for (const close of ['[data-action="cancel"]', '[data-action="close-dialog"]']) {
      const held = await heldAsks();
      endButton()?.click();
      const button = document.querySelector<HTMLButtonElement>(`[data-dialog="end"] ${close}`);
      expect(button?.disabled).toBe(false);
      button?.click();
      await flush();
      expect(endRequest()).toBeNull();
      held.answer(mergePlan());
      await flush();
      expect(calls("conversation.end")).toEqual([]);
      dispose?.();
      document.body.innerHTML = "";
    }
  });

  it("opened from a card, asks and ends with that card, and its Cancel declines it cancelled", async () => {
    serve(() => mergePlan());
    await mount();
    openEnd({ conversation: "c", action: merge, card: "k1" });
    await flush();
    expect(calls("conversation.endPlan")).toEqual([{ conversation: "c", action: "merge", card: "k1" }]);
    expect(q("[data-end-card]")).not.toBeNull();
    endButton()?.click();
    await flush();
    expect(calls("conversation.end")).toEqual([{ conversation: "c", action: "merge", options: { how: "squash", message: "Fix the runner" }, card: "k1" }]);

    openEnd({ conversation: "c", action: merge, card: "k1" });
    await flush();
    document.querySelector<HTMLButtonElement>('[data-dialog="end"] [data-action="cancel"]')?.click();
    await flush();
    expect(fakes.answerCard).toHaveBeenCalledWith("k1", { kind: "confirmation", choice: "decline", reason: "cancelled" });
    expect(endRequest()).toBeNull();
  });

  it("closes from the menu without answering any card", async () => {
    serve(() => mergePlan());
    await mount();
    openEnd({ conversation: "c", action: merge, card: null });
    await flush();
    document.querySelector<HTMLButtonElement>('[data-dialog="end"] [data-action="cancel"]')?.click();
    await flush();
    expect(fakes.answerCard).not.toHaveBeenCalled();
    expect(endRequest()).toBeNull();
  });

  const cancelButton = () => document.querySelector<HTMLButtonElement>('[data-dialog="end"] [data-action="cancel"]');
  const header = (state: string) => ({ id: "c", workspace: "dev", state });
  const card = (status: string) => ({ k1: { id: "k1", conversationId: "c", owner: "papote", kind: "confirmation", status } });

  it("closes on Cancel when the card is no longer pending (a conflict: nothing to decline)", async () => {
    serve(() => mergePlan());
    fakes.answerCard.mockRejectedValueOnce(new RpcFailure({ code: codes.conflict, message: "card is not pending" }));
    await mount();
    openEnd({ conversation: "c", action: merge, card: "k1" });
    await flush();
    cancelButton()?.click();
    await flush();
    expect(endRequest()).toBeNull();
  });

  it("closes when its card settles, or when a card-less dialog's conversation stops being on your turn", async () => {
    serve(() => mergePlan());
    await mount();
    fakes.conversation.set({ conversation: header("needs-you"), cards: card("pending") });
    openEnd({ conversation: "c", action: merge, card: "k1" });
    await flush();
    expect(endRequest()).not.toBeNull();
    fakes.conversation.set({ conversation: header("working"), cards: card("declined") });
    await flush();
    expect(endRequest()).toBeNull();
    fakes.conversation.set({ conversation: header("your-turn"), cards: {} });
    openEnd({ conversation: "c", action: merge, card: null });
    await flush();
    expect(endRequest()).not.toBeNull();
    fakes.conversation.set({ conversation: header("working"), cards: {} });
    await flush();
    expect(endRequest()).toBeNull();
  });

  it("does not replace the request while its call is under way", async () => {
    let finish: (v: unknown) => void = () => undefined;
    serve(() => mergePlan(), () => new Promise((r) => { finish = r; }));
    await mount();
    openEnd({ conversation: "c", action: merge, card: null });
    await flush();
    endButton()?.click();
    await flush();
    openEnd({ conversation: "c", action: discard, card: null });
    expect(endRequest()?.action.id).toBe("merge");
    finish({ conversation: { id: "c" } });
    await flush();
    expect(endRequest()).toBeNull();
  });

  it("does not ask the plan again for a card’s choice", async () => {
    serve(() => mergePlan());
    await mount();
    openEnd({ conversation: "c", action: merge, card: "k1" });
    await flush();
    document.querySelector<HTMLElement>('[data-end-option="how"] button:not([aria-pressed="true"])')?.click();
    await flush();
    expect(calls("conversation.endPlan")).toHaveLength(1);
  });
});
