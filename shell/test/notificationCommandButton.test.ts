// @vitest-environment jsdom
// A notification's button that runs a command says which command on the button itself, not only in
// its tooltip: a plugin chooses the label, and the person reads what the press runs.

import type { Card } from "@bindings/Card";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { CardView } from "../src/ui/cards/CardView";

function notification(action: Record<string, string>): Card {
  return {
    id: "n2", conversationId: "c1", owner: "papote", toolCallId: "tc1", turnId: "t", createdAt: 0,
    settledAt: null, kind: "notification", status: null, outcome: null, fallback: "Done",
    data: { title: "Done", body: "All good", action },
  };
}

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function draw(card: Card): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(CardView, { card, settings: null, workspace: "dev" }), host);
  return host;
}

describe("a notification's command button", () => {
  it("shows the command on the button, beside the plugin's label", () => {
    const host = draw(notification({ label: "Open the report", command: "demo.wipe" }));
    const button = host.querySelector('[data-action="notify-action"]');
    expect(button?.textContent).toContain("Open the report");
    expect(button?.querySelector("[data-notify-runs]")?.textContent).toContain("demo.wipe");
  });

  it("adds nothing for a link", () => {
    const host = draw(notification({ label: "Open", link: "/w/dev?c=c_x" }));
    const button = host.querySelector('[data-action="notify-action"]');
    expect(button?.textContent).toBe("Open");
    expect(button?.querySelector("[data-notify-runs]")).toBeNull();
  });
});
