// @vitest-environment jsdom
// A plugin's confirmation card with `choices` (ui/cards/ConfirmChoices.tsx): one button per choice
// and Cancel…; a choice naming an end action of the conversation's folder filler opens the end
// dialog on the card, any other answers it with its `pick`; the settled card shows the pick. The
// gate's card of a command draws its three choices (Allow once, Always allow, Never) the same way.

import type { Card } from "@bindings/Card";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const fakes = vi.hoisted(() => ({
  pluginsFailed: false,
  /** Whether the conversation owns its folder; false: an agent prepared it in its caller's. */
  owns: true,
  answerCard: vi.fn<(id: string, answer: unknown) => Promise<void>>(() => Promise.resolve()),
}));
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  const ready = (data: unknown) => () => ({ status: "ready", error: null, errorCode: null, data });
  const header = {
    id: "c", workspace: "dev", state: "needs-you", workingFolder: { plugin: "git", path: ".papote/work/fix", label: "worktree papote/fix" },
    get ownWorkingFolder() { return fakes.owns; },
    get preparedBy() { return fakes.owns ? undefined : { conversation: "c_caller", agent: "rust.writer", sharedFolder: true }; },
  };
  const plugins = { plugins: { git: { id: "git", added: {}, workingFolder: [{ handler: "worktree", end: [{ id: "push", title: "End and push to a branch" }, { id: "discard", title: "End and discard", danger: true, immediate: true }] }] } } };
  return {
    ...real,
    answerCard: fakes.answerCard,
    useConversation: () => ready({ conversation: header, cards: {} }),
    useTopic: (name: () => string | null) => () =>
      fakes.pluginsFailed ? { status: "error", error: "offline", errorCode: null, data: undefined } : ready(name() === "workspace/dev/plugins" ? plugins : undefined)(),
  };
});

const { CardView } = await import("../src/ui/cards/CardView");
const { endRequest, closeEnd } = await import("../src/state/conversationEnd");

function choiceCard(over: Record<string, unknown> = {}): Card {
  return {
    id: "k1", conversationId: "c", owner: "papote", toolCallId: "call", turnId: "t", createdAt: 0, settledAt: null,
    kind: "confirmation", status: "pending", outcome: null, fallback: "Git asks: Finish papote/fix",
    data: {
      source: "plugin", action: "Finish papote/fix", details: "3 commits ahead of develop", why: "hard-to-undo", tool: "demo.finish",
      plugin: { id: "git", name: "Git" },
      choices: [
        { id: "push", title: "End and push to a branch", icon: "upload" },
        { id: "later", title: "Keep it for later" },
        { id: "discard", title: "End and discard", danger: true },
      ],
    },
    ...over,
  } as unknown as Card;
}

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { fakes.pluginsFailed = false; fakes.owns = true; closeEnd(); dispose?.(); dispose = undefined; document.body.innerHTML = ""; fakes.answerCard.mockClear(); });

function mount(card: Card): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(CardView, { card, settings: null, workspace: "dev" }), host);
  return host;
}
const flush = () => new Promise((r) => setTimeout(r, 0));
const choice = (host: HTMLElement, id: string) => host.querySelector<HTMLButtonElement>(`[data-action="choice"][data-choice="${id}"]`);

describe("a card with choices", () => {
  it("draws one button per choice, the first as primary, and Cancel… in place of Confirm and Decline…", () => {
    const host = mount(choiceCard());
    const buttons = [...host.querySelectorAll('[data-action="choice"]')].map((b) => b.textContent);
    expect(buttons).toEqual(["End and push to a branch", "Keep it for later", "End and discard"]);
    expect(choice(host, "push")?.getAttribute("data-tone")).toBe("primary");
    expect(choice(host, "discard")?.getAttribute("data-tone")).toBe("danger");
    expect(host.querySelector('[data-action="confirm"]')).toBeNull();
    expect(host.querySelector('[data-action="decline-open"]')?.textContent).toBe("Cancel…");
  });

  it("opens the end dialog on the card for a choice that is an end action, without answering", () => {
    const host = mount(choiceCard());
    choice(host, "push")?.click();
    expect(fakes.answerCard).not.toHaveBeenCalled();
    expect(endRequest()).toEqual({ conversation: "c", action: { id: "push", title: "End and push to a branch" }, card: "k1" });
  });

  it("answers the card at once through the end for an action that ends at once, its choices off meanwhile", async () => {
    const { connection } = await import("../src/state/client");
    let answer: (v: unknown) => void = () => undefined;
    const request = vi.spyOn(connection, "request").mockImplementation(() => new Promise((resolve) => { answer = resolve; }));
    const host = mount(choiceCard());
    choice(host, "discard")?.click();
    expect(request.mock.calls).toEqual([["conversation.end", { conversation: "c", action: "discard", card: "k1" }]]);
    expect(endRequest()).toBeNull();
    expect(fakes.answerCard).not.toHaveBeenCalled();
    expect(choice(host, "push")?.hasAttribute("disabled")).toBe(true);
    answer({ conversation: { id: "c" } });
    await vi.waitFor(() => { expect(choice(host, "push")?.hasAttribute("disabled")).toBe(false); });
    request.mockRestore();
  });

  it("turns off the end actions of a folder the conversation does not own, saying whose it is", async () => {
    fakes.owns = false;
    const host = mount(choiceCard());
    expect(choice(host, "push")?.hasAttribute("disabled")).toBe(true);
    expect(choice(host, "discard")?.hasAttribute("disabled")).toBe(true);
    expect(host.querySelector("[data-choices-shared]")?.textContent).toContain("made for another conversation");
    choice(host, "push")?.click();
    expect(endRequest()).toBeNull();
    // A choice that is no end action still answers the card.
    choice(host, "later")?.click();
    await flush();
    expect(fakes.answerCard).toHaveBeenCalledWith("k1", { kind: "confirmation", choice: "confirm", pick: "later" });
  });

  it("answers any other choice at once with its pick", async () => {
    const host = mount(choiceCard());
    choice(host, "later")?.click();
    await flush();
    expect(fakes.answerCard).toHaveBeenCalledWith("k1", { kind: "confirmation", choice: "confirm", pick: "later" });
    expect(endRequest()).toBeNull();
  });

  it("says why the choices are off when the plugins could not be read, and retries the subscription", async () => {
    const { topics } = await import("../src/state/client");
    const refresh = vi.spyOn(topics, "refresh").mockImplementation(() => undefined);
    fakes.pluginsFailed = true;
    const host = mount(choiceCard());
    expect(host.querySelector("[data-choices-error]")?.textContent).toContain("offline");
    expect(choice(host, "push")?.hasAttribute("disabled")).toBe(true);
    host.querySelector<HTMLButtonElement>('[data-action="retry"]')?.click();
    expect(refresh).toHaveBeenCalledTimes(1);
    expect(refresh.mock.calls[0]?.[0]("workspace/dev/plugins")).toBe(true);
    refresh.mockRestore();
  });

  it("settles to the choice picked", () => {
    const host = mount(choiceCard({ status: "answered", outcome: { decision: "confirmed", reason: null, pick: "push" } }));
    const line = host.querySelector("[data-pick]");
    expect(line?.getAttribute("data-pick")).toBe("push");
    expect(line?.textContent).toBe("✓ End and push to a branch: Finish papote/fix");
  });

  it("settles a Cancel as declined", () => {
    const host = mount(choiceCard({ status: "answered", outcome: { decision: "declined", reason: "cancelled" } }));
    expect(host.textContent).toContain("You declined");
    expect(host.textContent).toContain("cancelled");
  });
});

/** The gate's card of a command (`papote.run_trimmed`), with its three answers. */
function gateCard(over: Record<string, unknown> = {}): Card {
  return choiceCard({
    fallback: "Run cargo test",
    data: {
      source: "gate", action: "Run cargo test", details: "", why: "changes-workspace", tool: "papote.run_trimmed", target: "program:cargo",
      choices: [
        { id: "allow-once", title: "Allow once" },
        { id: "always-allow", title: "Always allow" },
        { id: "never", title: "Never", danger: true },
      ],
    },
    ...over,
  });
}

describe("the gate's card of a command", () => {
  it("draws Allow once (primary), Always allow and Never (danger) in place of Confirm, with Cancel…, and names the item", () => {
    const host = mount(gateCard());
    expect([...host.querySelectorAll('[data-action="choice"]')].map((b) => b.textContent)).toEqual(["Allow once", "Always allow", "Never"]);
    expect(choice(host, "allow-once")?.getAttribute("data-tone")).toBe("primary");
    expect(choice(host, "never")?.getAttribute("data-tone")).toBe("danger");
    expect(host.querySelector('[data-action="confirm"]')).toBeNull();
    expect(host.querySelector('[data-action="decline-open"]')?.textContent).toBe("Cancel…");
    expect(host.querySelector("[data-gate-target]")?.textContent).toBe("program:cargo");
    expect(host.querySelector("[data-gate-choices]")?.textContent).toContain("Always deny");
  });

  it("answers each choice with confirm and its pick, at once", async () => {
    for (const id of ["allow-once", "always-allow", "never"]) {
      const host = mount(gateCard());
      choice(host, id)?.click();
      await flush();
      expect(fakes.answerCard).toHaveBeenLastCalledWith("k1", { kind: "confirmation", choice: "confirm", pick: id });
      expect(endRequest()).toBeNull();
      dispose?.();
      dispose = undefined;
      document.body.innerHTML = "";
    }
  });

  it("keeps Confirm on a gate card without choices", () => {
    const host = mount(gateCard({ data: { source: "gate", action: "Run cargo test", details: "", why: "changes-workspace", tool: "papote.run_trimmed" } }));
    expect(host.querySelector('[data-action="confirm"]')).not.toBeNull();
    expect(host.querySelector('[data-action="choice"]')).toBeNull();
  });

  it("settles to the choice picked", () => {
    const host = mount(gateCard({ status: "answered", outcome: { decision: "confirmed", reason: null, pick: "never" } }));
    expect(host.querySelector("[data-pick]")?.textContent).toBe("✓ Never: Run cargo test");
  });
});
