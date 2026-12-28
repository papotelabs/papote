// @vitest-environment jsdom
// A permission card (`papote.request_permission`'s gate card, a `confirmation` with `grant`): the item
// in words with the raw item in mono, its size as a badge, the asker's reason quoted, and a note
// naming the plugin as who gets it. A large one is careful, with Allow and Deny of equal weight:
// Deny declines at once, a reason stays optional. A card without `grant` is drawn as before.

import type { Card } from "@bindings/Card";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const answerCard = vi.hoisted(() => vi.fn<(id: string, answer: unknown) => Promise<void>>(() => Promise.resolve()));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), answerCard }));

import { CardView } from "../src/ui/cards/CardView";
import { codeSpans, granteeOf, sizeLook } from "../src/ui/cards/GrantFacts";
import { confirmNote, confirmTone, detailsInView } from "../src/state/cardOutcomes";

function permissionCard(size: string | null, over: Record<string, unknown> = {}): Card {
  return {
    id: "k_g",
    conversationId: "c",
    owner: "papote",
    toolCallId: "call_1",
    turnId: "t",
    createdAt: 0,
    settledAt: null,
    kind: "confirmation",
    status: "pending",
    data: {
      source: "gate",
      action: "Add a permission to Demo",
      details: "**Item** `program:powershell`",
      why: "grants-reach",
      tool: "papote.request_permission",
      ...(size === null ? {} : {
        grant: { plugin: "demo", pluginName: "Demo", item: "program:powershell", says: "Runs `powershell` as you", size, reason: "To run the release script." },
      }),
    },
    outcome: null,
    fallback: "Add a permission to Demo",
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

describe("a permission card's face", () => {
  it("shows the item in words and in mono, its size, the reason as the asker's words, and the plugin as grantee", () => {
    const host = mount(permissionCard("medium"));
    expect(host.querySelector("[data-grant-says]")?.textContent).toBe("Runs powershell as you");
    expect(host.querySelector("[data-grant-says] code")?.textContent).toBe("powershell");
    expect(host.querySelector("[data-grant-item]")?.textContent).toBe("program:powershell");
    expect(host.querySelector("[data-grant] strong")?.textContent).toBe("Medium");
    expect(host.querySelector("[data-grant-reason]")?.textContent).toBe("the Assistant says: “To run the release script.”");
    const note = host.querySelector("[data-note]")?.textContent ?? "";
    expect(note).toContain("Demo gets this permission in this workspace, not the agent");
    expect(note).not.toContain("gives the Assistant");
    // Not large: Confirm stays primary, Decline… opens the reason.
    expect(button(host, "confirm")?.dataset.tone).toBe("primary");
    expect(button(host, "decline-open")?.textContent).toBe("Decline…");
    expect(host.querySelector("fieldset")?.dataset.tone).toBe("notable");
  });

  it("is careful when large, with Allow and Deny of equal weight; Deny declines at once", async () => {
    const host = mount(permissionCard("large"));
    expect(host.querySelector("fieldset")?.dataset.tone).toBe("careful");
    expect(host.querySelector("[data-note]")?.textContent).toContain("A large permission.");
    const allow = button(host, "confirm");
    const deny = button(host, "decline");
    expect(allow?.textContent).toBe("Allow");
    expect(deny?.textContent).toBe("Deny");
    expect(allow?.dataset.tone).toBe(deny?.dataset.tone);
    expect(allow?.className).toBe(deny?.className);
    deny?.click();
    await flush();
    expect(answerCard).toHaveBeenCalledWith("k_g", { kind: "confirmation", choice: "decline" });
  });

  it("keeps a reason optional behind Add a reason, sent with Deny with this reason", async () => {
    const host = mount(permissionCard("large"));
    const form = host.querySelector("form");
    expect(form?.hidden).toBe(true);
    button(host, "decline-open")?.click();
    expect(form?.hidden).toBe(false);
    expect(button(host, "decline-open")?.getAttribute("aria-expanded")).toBe("true");
    const field = form?.querySelector("input");
    if (!field) throw new Error("no reason field");
    field.value = "Not now";
    field.dispatchEvent(new InputEvent("input", { bubbles: true }));
    button(host, "decline-reason")?.click();
    await flush();
    expect(answerCard).toHaveBeenCalledWith("k_g", { kind: "confirmation", choice: "decline", reason: "Not now" });
  });

  it("draws a card without grant as before", () => {
    const host = mount(permissionCard(null));
    expect(host.querySelector("[data-grant]")).toBeNull();
    expect(host.querySelector("[data-note]")?.textContent).toBe("This gives the Assistant access it doesn't have yet.");
    expect(button(host, "confirm")?.textContent).toBe("Confirm");
  });
});

describe("the grant's parts", () => {
  it("cuts the words at their backticks, an unpaired one kept", () => {
    expect(codeSpans("Runs `git` here")).toEqual([{ text: "Runs ", code: false }, { text: "git", code: true }, { text: " here", code: false }]);
    expect(codeSpans("a ` b")).toEqual([{ text: "a ` b", code: false }]);
  });
  it("names the size, and keeps an unknown one as written", () => {
    expect(sizeLook("large")).toEqual({ tone: "danger", word: "Large" });
    expect(sizeLook("small").tone).toBe("neutral");
    expect(sizeLook("huge")).toEqual({ tone: "neutral", word: "huge" });
    expect(sizeLook(3)).toEqual({ tone: "neutral", word: "" });
  });
  it("names the grantee by its name, else its id", () => {
    expect(granteeOf({ plugin: "demo", pluginName: " ", item: "x:y", says: "", size: "small", reason: "" })).toBe("demo");
    expect(granteeOf({ plugin: "demo", pluginName: "Demo", item: "x:y", says: "", size: "small", reason: "" })).toBe("Demo");
  });
  it("makes a large grant careful and keeps its details folded", () => {
    expect(confirmTone("grants-reach", false, "large")).toBe("careful");
    expect(confirmTone("grants-reach", false, "medium")).toBe("notable");
    expect(detailsInView("careful", "gate", "grants-reach", true)).toBe(false);
    expect(detailsInView("careful", "gate", "grants-reach")).toBe(true);
    expect(confirmNote("grants-reach", false, "Reviewer", { plugin: "Git", workspace: "Dev", size: "small" })).toEqual({
      text: "Git gets this permission in Dev, not the agent: its tools use it from then on, whichever agent calls them.",
      icon: "key",
    });
  });
});
