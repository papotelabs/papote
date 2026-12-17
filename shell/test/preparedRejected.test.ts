// @vitest-environment jsdom
// The "Conversation prepared with {agent}" card (`papote.call_agent` mode `new`) once the person
// rejects that conversation: the server sets its status to `declined`, and back to null on Undo.
// Declined, it says Rejected and offers no Open conversation button; restored, it is as before.

import type { Card } from "@bindings/Card";
import type { CardStatus } from "@bindings/CardStatus";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { CardView } from "../src/ui/cards/CardView";

function prepared(status: CardStatus | null): Card {
  return {
    id: "n1", conversationId: "c_preparer", owner: "papote", toolCallId: "tc1", turnId: "t", createdAt: 0,
    settledAt: status === null ? null : 1, kind: "notification", status, outcome: null,
    fallback: "Conversation prepared with reviewer",
    data: {
      title: "Conversation prepared with reviewer", body: "Review the patch",
      action: { label: "Open conversation", link: "/w/dev?c=c_prepared" },
    },
  };
}

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const button = (host: HTMLElement) => host.querySelector('[data-action="notify-action"]');

describe("a prepared conversation's card, rejected then restored", () => {
  it("says Rejected with no Open button while declined, and is back to normal when the status is null again", () => {
    const [card, setCard] = createSignal(prepared(null));
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(CardView, { get card() { return card(); }, settings: null, workspace: "dev" }), host);

    expect(button(host)?.textContent).toBe("Open conversation");
    expect(host.querySelector("[data-rejected]")).toBeNull();

    setCard(prepared("declined"));
    expect(button(host)).toBeNull();
    expect(host.querySelector("[data-rejected]")).not.toBeNull();
    expect(host.querySelector("[data-settled]")?.textContent).toContain("Rejected");
    expect(host.textContent).toContain("Conversation prepared with reviewer");

    setCard(prepared(null));
    expect(button(host)?.textContent).toBe("Open conversation");
    expect(host.querySelector("[data-rejected]")).toBeNull();
    expect(host.textContent).not.toContain("Rejected");
  });
});
