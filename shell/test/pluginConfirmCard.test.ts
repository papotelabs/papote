// @vitest-environment jsdom
// A plugin's own `confirm.ask` drawn as a confirmation card (`source: "plugin"`): headed by the
// plugin, not Papote, with its target and warnings; never an Always allow; a type-to-confirm field
// that keeps Confirm off until it matches and sends what was typed; a refusal (-32602) keeps the
// card open with the server's words.

import type { Card } from "@bindings/Card";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";

const answerCard = vi.hoisted(() => vi.fn<(id: string, answer: unknown) => Promise<void>>(() => Promise.resolve()));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), answerCard }));

import { CardView } from "../src/ui/cards/CardView";
import { untilTyped } from "../src/ui/cards/PluginConfirmParts";
import { confirmationEntries } from "../src/ui/cards/cardMenus";

function pluginCard(data: Record<string, unknown> = {}, over: Record<string, unknown> = {}): Card {
  return {
    id: "k_p",
    conversationId: "c",
    owner: "papote",
    toolCallId: "call_1",
    turnId: "t",
    createdAt: 0,
    settledAt: null,
    kind: "confirmation",
    status: "pending",
    data: {
      source: "plugin",
      action: "Force-push main",
      details: "Rewrites **3 commits** on the remote.",
      why: "hard-to-undo",
      tool: "git.push",
      plugin: { id: "git", name: "Git" },
      target: "origin/main",
      warnings: ["Others' work on main is lost", "CI runs again"],
      ...data,
    },
    outcome: null,
    fallback: "Git asks: Force-push main",
    ...over,
  } as unknown as Card;
}

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; answerCard.mockReset(); answerCard.mockImplementation(() => Promise.resolve()); });

function mount(card: Card): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(CardView, { card, settings: null, workspace: null }), host);
  return host;
}

const button = (host: HTMLElement, action: string) => host.querySelector<HTMLButtonElement>(`[data-action="${action}"]`);
const flush = () => new Promise((r) => setTimeout(r, 0));
function type(host: HTMLElement, text: string): void {
  const field = host.querySelector<HTMLInputElement>('[data-field="typed"]');
  if (field === null) throw new Error("no type-to-confirm field");
  field.value = text;
  field.dispatchEvent(new InputEvent("input", { bubbles: true }));
}

describe("a plugin's confirmation card", () => {
  it("is headed by the plugin, not Papote, with its action, target and warnings", () => {
    const host = mount(pluginCard());
    const head = host.querySelector("[data-plugin-asks]");
    expect(head?.getAttribute("data-plugin-asks")).toBe("git");
    expect(head?.textContent).toContain("Git asks");
    expect(head?.textContent).toContain("a plugin, not Papote");
    expect(host.textContent).not.toContain("asked by");
    expect(host.textContent).toContain("Force-push main");
    const target = host.querySelector("[data-target] code");
    expect(target?.textContent).toBe("origin/main");
    const warnings = [...host.querySelectorAll("[data-warnings] li")].map((li) => li.textContent);
    expect(warnings).toEqual(["Others' work on main is lost", "CI runs again"]);
    expect(host.querySelector("[data-warnings]")?.getAttribute("aria-label")).toBe("Warnings from Git");
    expect(host.textContent).toContain("3 commits");
  });

  it("names the plugin by its id when it has no name", () => {
    const host = mount(pluginCard({ plugin: { id: "deploy", name: " " } }));
    expect(host.querySelector("[data-plugin-asks]")?.textContent).toContain("deploy asks");
  });

  it("draws no target and no warnings when the plugin gave none", () => {
    const host = mount(pluginCard({ target: undefined, warnings: undefined }));
    expect(host.querySelector("[data-target]")).toBeNull();
    expect(host.querySelector("[data-warnings]")).toBeNull();
  });

  it("never offers Always allow, even with a host or firstUse set", () => {
    const host = mount(pluginCard({ firstUse: true, host: "example.com" }));
    expect(button(host, "always-allow")).toBeNull();
    expect(button(host, "confirm")?.textContent).toBe("Confirm");
    expect(host.textContent).not.toContain("Always allow");
  });

  it("confirms at once without typeToConfirm, with no typed", async () => {
    const host = mount(pluginCard());
    expect(host.querySelector('[data-field="typed"]')).toBeNull();
    button(host, "confirm")?.click();
    await flush();
    expect(answerCard).toHaveBeenCalledWith("k_p", { kind: "confirmation", choice: "confirm" });
  });

  it("keeps Confirm off until the exact text is typed, then sends it as typed", async () => {
    const host = mount(pluginCard({ typeToConfirm: "main" }));
    expect(host.querySelector("[data-type-to-confirm] label")?.textContent).toBe("Type main to confirm");
    expect(button(host, "confirm")?.disabled).toBe(true);
    button(host, "confirm")?.click();
    expect(answerCard).not.toHaveBeenCalled();
    type(host, "Main");
    expect(button(host, "confirm")?.disabled).toBe(true);
    type(host, "main ");
    expect(button(host, "confirm")?.disabled).toBe(true);
    type(host, "main");
    expect(button(host, "confirm")?.disabled).toBe(false);
    button(host, "confirm")?.click();
    await flush();
    expect(answerCard).toHaveBeenCalledTimes(1);
    expect(answerCard).toHaveBeenCalledWith("k_p", { kind: "confirmation", choice: "confirm", typed: "main" });
  });

  it("declines without typing", async () => {
    const host = mount(pluginCard({ typeToConfirm: "main" }));
    button(host, "decline-open")?.click();
    button(host, "decline")?.click();
    await flush();
    expect(answerCard).toHaveBeenCalledWith("k_p", { kind: "confirmation", choice: "decline" });
  });

  it("stays open with the server's words when the answer is refused", async () => {
    answerCard.mockImplementationOnce(() => Promise.reject(new RpcFailure({ code: codes.invalidParams, message: 'type "main" exactly to confirm' })));
    const host = mount(pluginCard({ typeToConfirm: "main" }));
    type(host, "main");
    button(host, "confirm")?.click();
    await flush();
    expect(host.querySelector('[role="alert"]')?.textContent).toBe('type "main" exactly to confirm');
    expect(host.querySelector("[data-settled]")).toBeNull();
    expect(button(host, "confirm")?.disabled).toBe(false);
    expect(host.querySelector<HTMLInputElement>('[data-field="typed"]')?.value).toBe("main");
  });

  it("keeps the menu's Confirm off too until the text matches", () => {
    const entries = confirmationEntries({ answered: false, busy: false }, { confirm: () => undefined, decline: () => undefined });
    const confirm = (ok: boolean) => entries.map(untilTyped(ok)).find((e) => typeof e === "object" && e.id === "confirm");
    expect(confirm(false)).toMatchObject({ disabled: true, detail: "Type the text above first" });
    expect(confirm(true)).toMatchObject({ disabled: false });
    expect(entries.map(untilTyped(false)).find((e) => typeof e === "object" && e.id === "decline")).toMatchObject({ disabled: false });
  });

  it("says the plugin's call ended when it expired", () => {
    const host = mount(pluginCard({}, { status: "expired" }));
    expect(host.textContent).toContain("Expired: the plugin's call ended before an answer");
  });
});
