// @vitest-environment jsdom
// Core cards drawn in a page (review S6): a secret's reveal that lands too late, the per-card timers,
// a question option's preview, the authentication link, the agent's name in the words, the budget
// card's settled line and the fallback card's links.

import type { Card } from "@bindings/Card";
import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const answerCard = vi.hoisted(() => vi.fn<(id: string, answer: unknown) => Promise<void>>(() => Promise.resolve()));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), answerCard }));
const reveal = vi.hoisted(() => ({ resolve: (value: string): void => { throw new Error(`no reveal waits for ${value}`); } }));
vi.mock("../src/state/secrets", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  revealSecret: () => new Promise<string>((resolve) => { reveal.resolve = resolve; }),
}));

import { AskerContext } from "../src/ui/cards/askerContext";
import { CardView } from "../src/ui/cards/CardView";

function card(kind: string, data: unknown, over: Record<string, unknown> = {}): Card {
  return {
    id: "k1", conversationId: "c", owner: "papote", toolCallId: null, turnId: "t", createdAt: Date.now(), settledAt: null,
    kind, status: "pending", data, outcome: null, fallback: `${kind} fallback`, ...over,
  } as unknown as Card;
}

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; vi.restoreAllMocks(); });

function mount(c: Card, agent: string | null = null): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(
    () => createComponent(AskerContext.Provider, {
      value: () => agent,
      get children(): JSX.Element { return createComponent(CardView, { card: c, settings: null, workspace: null }); },
    }),
    host,
  );
  return host;
}

const flush = () => new Promise((r) => setTimeout(r, 0));
/** The 1 s timers started since `spy` was set. */
const secondTimers = (spy: { mock: { calls: unknown[][] } }) => spy.mock.calls.filter((c) => c[1] === 1000).length;

describe("a secret's reveal", () => {
  const secret = () => card("secret", { label: "API key", secret: "secret:dice/key" }, { status: null });

  it("is not written once the card is gone", async () => {
    const host = mount(secret());
    host.querySelector<HTMLButtonElement>('[data-action="secret-show"]')?.click();
    const span = host.querySelector("[data-secret-value] span");
    dispose?.();
    dispose = undefined;
    reveal.resolve("s3cr3t");
    await flush();
    expect(span?.textContent).toBe("");
  });

  it("is not shown when Papote lost the focus meanwhile, and is shown otherwise", async () => {
    const focus = vi.spyOn(document, "hasFocus").mockReturnValue(false);
    const host = mount(secret());
    host.querySelector<HTMLButtonElement>('[data-action="secret-show"]')?.click();
    reveal.resolve("s3cr3t");
    await flush();
    expect(host.querySelector("[data-secret-shown]")).toBeNull();
    expect(host.textContent).not.toContain("s3cr3t");
    focus.mockReturnValue(true);
    host.querySelector<HTMLButtonElement>('[data-action="secret-show"]')?.click();
    reveal.resolve("s3cr3t");
    await flush();
    expect(host.querySelector("[data-secret-shown]")).not.toBeNull();
    expect(host.textContent).toContain("s3cr3t");
  });
});

describe("the per-card timers", () => {
  it("an agent call that has ended keeps no timer; a running one ticks", async () => {
    const spy = vi.spyOn(globalThis, "setInterval");
    mount(card("agent-call", { agent: "reviewer", task: "Review", run: "r1" }, { status: null, outcome: { outcome: "completed" } }));
    await flush();
    expect(secondTimers(spy)).toBe(0);
    dispose?.();
    mount(card("agent-call", { agent: "reviewer", task: "Review", run: "r1" }, { status: null }));
    await flush();
    expect(secondTimers(spy)).toBe(1);
  });

  it("a turn-failed card counts down only while it has a wait", async () => {
    const spy = vi.spyOn(globalThis, "setInterval");
    const failed = (extra: Record<string, unknown>) =>
      card("turn-failed", { reason: "rate-limit", provider: "p", model: "m", message: "slow down", ...extra });
    mount(failed({}));
    await flush();
    expect(secondTimers(spy)).toBe(0);
    dispose?.();
    const host = mount(failed({ retryAfterSeconds: 30 }));
    await flush();
    expect(secondTimers(spy)).toBe(1);
    expect(host.querySelector<HTMLButtonElement>('[data-action="retry"]')?.disabled).toBe(true);
  });
});

describe("the turn-failed card", () => {
  it("offers Retry, as the plugins and the rest of the shell say it, and sends the retry", () => {
    answerCard.mockClear();
    const host = mount(card("turn-failed", { reason: "other", provider: "p", model: "m", message: "boom" }));
    const again = host.querySelector<HTMLButtonElement>('[data-action="retry"]');
    expect(again?.textContent).toBe("Retry");
    expect(host.textContent).not.toContain("Try again");
    again?.click();
    expect(answerCard).toHaveBeenCalledWith("k1", { kind: "turn-failed", choice: "retry" });
  });

  it("links to the provider's settings on an authentication failure", () => {
    const host = mount(card("turn-failed", { reason: "authentication", provider: "p", model: "m", message: "401" }));
    const link = host.querySelector<HTMLAnchorElement>("[data-authentication] a[data-link=providers]");
    expect(link?.getAttribute("href")).toContain("/settings/agents/providers");
  });

  it("names the conversation's agent, not the Assistant", () => {
    const host = mount(card("turn-failed", { reason: "interrupted", provider: "p", model: "m", message: "" }), "Reviewer");
    expect(host.textContent).toContain("Reviewer is told so if you resume");
    expect(host.textContent).not.toContain("Assistant");
  });
});

describe("the agent's name on the other cards", () => {
  it("permission-refused says who goes on", () => {
    const data = { plugin: "dice", resource: "network", target: "https://x.test", allowOnce: true };
    const host = mount(card("permission-refused", data), "Reviewer");
    expect(host.textContent).toContain("Reviewer goes on");
    expect(host.textContent).not.toContain("Assistant");
  });

  it("add-plugin gives the reason as the agent's", () => {
    const data = {
      id: "dice", name: "Dice", version: "1.0.0", description: "", reason: "to roll", lends: { tools: [], agents: [], contributions: [] },
      requires: [], permissions: {}, unusableHere: [], requests: [], tools: [], install: { source: "s", sourceName: "Store" },
    };
    const host = mount(card("add-plugin", data), "Reviewer");
    expect(host.textContent).toContain("Why Reviewer proposes it:");
    expect(host.querySelector<HTMLInputElement>('input[aria-label="Reason, optional"]')?.placeholder).toBe("Reason (optional), told to Reviewer");
  });
});

describe("a question option's preview", () => {
  const data = (multiSelect: boolean) => ({
    questions: [{
      header: "Grace", question: "How long?", multiSelect,
      options: [{ label: "5 seconds", description: "", preview: "# five\n**as typed**" }, { label: "15 seconds", description: "" }],
    }],
  });
  const radio = (host: HTMLElement, value: string) => host.querySelector<HTMLInputElement>(`input[type=radio][value="${value}"]`);
  const shown = (host: HTMLElement) => host.querySelector<HTMLElement>("[data-question-preview]:not([hidden])");

  it("is drawn as written, never as Markdown, under its own option, and shows for the chosen one", () => {
    const host = mount(card("question", data(false)));
    const preview = host.querySelector<HTMLElement>("[data-question-preview]");
    expect(preview?.tagName).toBe("PRE");
    expect(preview?.hidden).toBe(true);
    expect(preview?.textContent).toBe("# five\n**as typed**");
    expect(preview?.querySelector("h1, strong")).toBeNull();
    expect(preview?.closest("[data-value]")?.getAttribute("data-value")).toBe("5 seconds");
    // A Tab stop so the keys scroll a wide sketch, named for what it is when the focus lands on it.
    expect(preview?.getAttribute("tabindex")).toBe("0");
    expect(preview?.getAttribute("role")).toBe("group");
    expect(preview?.getAttribute("aria-label")).toBe("Preview of 5 seconds");
    radio(host, "5 seconds")?.click();
    expect(shown(host)).toBe(preview);
    radio(host, "15 seconds")?.click();
    expect(shown(host)).toBeNull();
  });

  it("describes its option's radio, and shows for the option focused or hovered over the chosen one", () => {
    const host = mount(card("question", data(false)));
    const preview = host.querySelector<HTMLElement>("[data-question-preview]");
    expect(radio(host, "5 seconds")?.getAttribute("aria-describedby")).toBe(preview?.id);
    expect(radio(host, "15 seconds")?.hasAttribute("aria-describedby")).toBe(false);
    radio(host, "5 seconds")?.dispatchEvent(new FocusEvent("focusin", { bubbles: true }));
    expect(shown(host)).toBe(preview);
    radio(host, "5 seconds")?.dispatchEvent(new FocusEvent("focusout", { bubbles: true }));
    expect(shown(host)).toBeNull();
    // A pointer that moves onto the option shows it; one that leaves the options hides it again.
    radio(host, "5 seconds")?.dispatchEvent(new MouseEvent("pointermove", { bubbles: true, movementX: 1 }));
    expect(shown(host)).toBe(preview);
    radio(host, "5 seconds")?.closest("[role=radiogroup]")?.dispatchEvent(new MouseEvent("pointerleave"));
    expect(shown(host)).toBeNull();
  });

  it("of several, shows under the box last ticked, which it describes", () => {
    const host = mount(card("question", data(true)));
    const box = host.querySelector<HTMLInputElement>('[data-value="5 seconds"] input[type=checkbox]');
    const preview = host.querySelector<HTMLElement>("[data-question-preview]");
    expect(box?.getAttribute("aria-describedby")).toBe(preview?.id);
    box?.click();
    expect(shown(host)).toBe(preview);
    box?.click();
    expect(shown(host)).toBeNull();
  });
});

describe("a question's options", () => {
  it("drop a \"(recommended)\" the badge says, keep it as the value, and frame Other as the others", () => {
    const data = {
      questions: [{
        header: "Tests", question: "Which?", multiSelect: true,
        options: [{ label: "Unit (Recommended)", description: "Fast" }, { label: "Lint", description: "" }],
      }],
    };
    answerCard.mockClear();
    const host = mount(card("question", data));
    const frames = Array.from(host.querySelectorAll("[data-value]"));
    const labelOf = (frame: Element | undefined) => frame?.querySelector(".ui-choice-label")?.textContent ?? "";
    expect(labelOf(frames[0])).toBe("Unit Recommended");
    expect(labelOf(frames[2])).toBe("Other");
    // Every box, Other's too, framed as a choice: they line up and share one weight.
    expect(frames.map((f) => f.querySelector(":scope > label")?.className.includes("grid"))).toEqual([true, true, true]);
    host.querySelector<HTMLInputElement>("input[type=checkbox]")?.click();
    host.querySelector<HTMLButtonElement>('[data-action="submit-answer"]')?.click();
    expect(answerCard).toHaveBeenCalledWith("k1", expect.objectContaining({
      answers: [expect.objectContaining({ selected: ["Unit (Recommended)"] })],
    }));
  });
});

describe("a question card left partly blank", () => {
  const data = {
    questions: [
      { header: "Grace", question: "How long?", multiSelect: false, options: [{ label: "5 seconds", description: "" }] },
      { header: "Tests", question: "Which?", multiSelect: true, options: [{ label: "Race", description: "" }] },
    ],
  };
  const submit = (host: HTMLElement) => host.querySelector<HTMLButtonElement>('[data-action="submit-answer"]');

  it("names its notes field for a question to the agent", () => {
    const host = mount(card("question", data));
    const notes = host.querySelector<HTMLTextAreaElement>('textarea[aria-label="Additional notes or question on: Grace"]');
    expect(notes?.placeholder).toBe("Additional notes or question");
  });

  it("submits with only notes typed, the questions sent unanswered", async () => {
    answerCard.mockClear();
    const host = mount(card("question", data));
    expect(submit(host)?.disabled).toBe(true);
    const notes = host.querySelector<HTMLTextAreaElement>('textarea[aria-label="Additional notes or question on: Tests"]');
    if (notes === null) throw new Error("no notes field");
    notes.value = "Why these two?";
    notes.dispatchEvent(new InputEvent("input", { bubbles: true }));
    expect(submit(host)?.disabled).toBe(false);
    submit(host)?.click();
    await flush();
    expect(answerCard).toHaveBeenCalledWith("k1", {
      kind: "question",
      answers: [
        { index: 0, selected: [], other: null, notes: null, dismissed: false },
        { index: 1, selected: [], other: null, notes: "Why these two?", dismissed: false },
      ],
    });
  });
});

describe("the budget card's settled line", () => {
  const data = { scope: "turn", cap: "steps", spent: 100, limit: 100 };
  it("says continued only for that outcome, else the card's own words", () => {
    expect(mount(card("budget-paused", data, { status: "answered", outcome: { choice: "continued-once" } })).textContent).toContain("You continued once");
    dispose?.();
    const other = mount(card("budget-paused", data, { status: "declined", outcome: null }));
    expect(other.textContent).not.toContain("continued");
    expect(other.textContent).toContain("budget-paused fallback");
  });
});

describe("the budget card on a subscription", () => {
  it("says the turn's use of the plan's window in percent, and what Continue once allows", () => {
    const host = mount(card("budget-paused", { scope: "turn", cap: "cost", spent: 5, limit: 5, unit: "plan-percent", measured: true }));
    expect(host.textContent).toContain("Turn limit reached: 5 % in this turn");
    expect(host.querySelector("[data-action='continue-once']")?.getAttribute("title")).toBe("Allows another 5 %, then pauses again");
    dispose?.();
    const dollars = mount(card("budget-paused", { scope: "turn", cap: "cost", spent: 5, limit: 5, unit: "usd", currency: "USD" }));
    expect(dollars.textContent).toContain("Turn limit reached: $5.00 in this turn");
  });

  it("says the plan's usage was not reported rather than 0 %", () => {
    const host = mount(card("budget-paused", { scope: "turn", cap: "cost", spent: 0, limit: 5, unit: "plan-percent", measured: false }));
    expect(host.textContent).toContain("the plan's usage was not reported, so the cap could not be checked");
    expect(host.textContent).not.toContain("0 %");
  });
});

describe("a card this shell cannot draw", () => {
  it("draws its fallback's [[…]] as a chip, as a plugin card's fallback does", () => {
    const host = mount(card("from-the-future", {}, { fallback: "See [[files:readme.md|the readme]]" }));
    expect(host.querySelector("[data-fallback]")?.textContent).not.toContain("[[");
  });
});
