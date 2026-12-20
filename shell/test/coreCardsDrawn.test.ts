// @vitest-environment jsdom
// Core cards drawn in a page: the `working-folder-failed` card and its answers, and a card's buttons
// staying off between the answer's reply and the patch that settles it (wiki: Core tools and cards).

import type { Card } from "@bindings/Card";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const answerCard = vi.hoisted(() => vi.fn<(id: string, answer: unknown) => Promise<void>>(() => Promise.resolve()));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), answerCard }));

import { CardView } from "../src/ui/cards/CardView";

function wfCard(over: Record<string, unknown> = {}): Card {
  return {
    id: "w1",
    conversationId: "c",
    owner: "papote",
    toolCallId: null,
    turnId: "t",
    createdAt: 0,
    settledAt: null,
    kind: "working-folder-failed",
    status: "pending",
    data: { plugin: "git", message: "fatal: 'fix/x' is already checked out" },
    outcome: null,
    fallback: "Could not create the working folder (git): fatal",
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

const button = (host: HTMLElement, action: string) => host.querySelector<HTMLButtonElement>(`[data-action="${action}"]`);
const flush = () => new Promise((r) => setTimeout(r, 0));

describe("the working-folder-failed card", () => {
  it("draws the failure with Try again and Work in the workspace folder, not the fallback", () => {
    const host = mount(wfCard());
    expect(host.textContent).toContain("Couldn't make this conversation's working folder");
    expect(host.textContent).toContain("fatal: 'fix/x' is already checked out");
    expect(host.textContent).toContain("The turn hasn't started.");
    expect(button(host, "retry")?.textContent).toBe("Try again");
    expect(button(host, "workspace-folder")?.textContent).toBe("Work in the workspace folder");
  });

  it("sends each button's choice", () => {
    const host = mount(wfCard());
    button(host, "workspace-folder")?.click();
    expect(answerCard).toHaveBeenCalledWith("w1", { kind: "working-folder-failed", choice: "workspace-folder" });
  });

  it("says Try again makes a new folder when the folder is gone", () => {
    const host = mount(wfCard({ data: { plugin: "git", message: "The folder no longer exists", gone: true } }));
    expect(host.textContent).toContain("This conversation's working folder is gone");
    expect(host.textContent).toContain("Try again makes a new folder.");
  });

  it("settles to one line for each outcome, and to the fallback for one it cannot read", () => {
    const answered = (outcome: unknown, status = "answered") => mount(wfCard({ status, outcome })).textContent;
    expect(answered({ choice: "workspace-folder" })).toContain("You chose the workspace folder");
    dispose?.();
    expect(answered({ choice: "retried" })).toContain("You tried again to make the working folder");
    dispose?.();
    expect(answered(null, "expired")).toContain("The turn was stopped before the working folder was made");
    dispose?.();
    expect(answered({ choice: "unknown" })).toContain("Could not create the working folder (git): fatal");
  });
});

describe("a card's buttons between the answer's reply and the settle patch", () => {
  it("stay off once the answer was taken while the card is still pending", async () => {
    const host = mount(wfCard());
    button(host, "retry")?.click();
    await flush();
    expect(answerCard).toHaveBeenCalledTimes(1);
    expect(button(host, "retry")?.disabled).toBe(true);
    button(host, "retry")?.click();
    expect(answerCard).toHaveBeenCalledTimes(1);
  });

  it("come back on after a failed answer", async () => {
    answerCard.mockImplementationOnce(() => Promise.reject(new Error("offline")));
    const host = mount(wfCard());
    button(host, "retry")?.click();
    await flush();
    expect(button(host, "retry")?.disabled).toBe(false);
    expect(host.querySelector('[role="alert"]')?.textContent).toContain("offline");
  });
});
