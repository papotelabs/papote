// @vitest-environment jsdom
// The Investigate button (ui/InvestigateButton.tsx) and the Explain "?" (ui/ExplainButton.tsx) with
// its block (ui/ExplainBlock.tsx), drawn: busy while it starts, a failed start said for a few seconds, the
// block's loader, answer, and failure with Try again and Investigate, hide and show asking once.

import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const startConversation = vi.hoisted(() => vi.fn<(workspace: string | null, text: string) => Promise<string>>());
const explainCard = vi.hoisted(() => vi.fn<(conversation: string, card: string) => Promise<string>>());
const navigate = vi.hoisted(() => vi.fn<(href: string) => void>());
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), startConversation, explainCard }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate, framedWorkspace: () => "dev" }));

import { InvestigateButton, InvestigateError } from "../src/ui/InvestigateButton";
import { ExplainOpen, explainFailureContext } from "../src/ui/ExplainBlock";
import { ExplainButton, createExplain } from "../src/ui/ExplainButton";

let dispose: (() => void) | undefined;
beforeEach(() => { vi.useFakeTimers(); });
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  vi.useRealTimers();
  vi.resetAllMocks();
});

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw as () => Element, host);
  return host;
}
const button = (host: HTMLElement, action: string) => host.querySelector<HTMLButtonElement>(`[data-action="${action}"]`);
const settle = () => vi.advanceTimersByTimeAsync(0);
const deferred = <T,>() => {
  let resolve!: (v: T) => void;
  const promise = new Promise<T>((r) => { resolve = r; });
  return { promise, resolve };
};

describe("InvestigateButton", () => {
  const ctx = { surface: "toast", message: "Boom", at: 0 } as const;

  it("starts the conversation once, greyed meanwhile, then opens it", async () => {
    const d = deferred<string>();
    startConversation.mockReturnValue(d.promise);
    const host = mount(() => createComponent(InvestigateButton, { context: ctx }));
    const press = button(host, "investigate");
    expect(press?.disabled).toBe(false);
    press?.click();
    await settle();
    expect(press?.disabled).toBe(true);
    press?.click();
    d.resolve("c_new");
    await settle();
    expect(startConversation).toHaveBeenCalledTimes(1);
    expect(press?.disabled).toBe(false);
    expect(navigate).toHaveBeenCalledTimes(1);
  });

  it("reads a context given as a function at the press", async () => {
    startConversation.mockResolvedValue("c_new");
    let message = "first";
    const host = mount(() => createComponent(InvestigateButton, { context: () => ({ ...ctx, message }), class: "mine" }));
    expect(host.querySelector("[data-investigate]")?.className).toBe("mine");
    message = "second";
    button(host, "investigate")?.click();
    await settle();
    expect(startConversation).toHaveBeenCalledWith("dev", expect.stringContaining("second"));
  });

  it("says why a start failed, for a few seconds", async () => {
    startConversation.mockRejectedValue(new Error("no backend"));
    const host = mount(() => createComponent(InvestigateButton, { context: ctx }));
    button(host, "investigate")?.click();
    await settle();
    expect(host.querySelector('[role="alert"]')?.textContent).toContain("no backend");
    expect(navigate).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(6000);
    expect(host.querySelector('[role="alert"]')).toBeNull();
  });
});

describe("InvestigateError", () => {
  it("sends the area, the message, the plugin and the details", async () => {
    startConversation.mockResolvedValue("c_new");
    const host = mount(() => createComponent(InvestigateError, { surface: "settings", area: "Providers", message: "No key", plugin: "claude", details: { Provider: "x" }, class: "c" }));
    expect(host.querySelector("[data-investigate]")?.className).toBe("c");
    button(host, "investigate")?.click();
    await settle();
    const text = startConversation.mock.calls[0]?.[1] ?? "";
    expect(text).toContain("No key");
    expect(text).toContain("- Page or section: Providers");
    expect(text).toContain("- Provider: x");
    expect(text).toContain("`claude`");
  });

  it("works with the plugin and details left out", async () => {
    startConversation.mockResolvedValue("c_new");
    const host = mount(() => createComponent(InvestigateError, { surface: "install", area: "Store", message: "Down" }));
    button(host, "investigate")?.click();
    await settle();
    expect(startConversation.mock.calls[0]?.[1]).not.toContain("Plugin:");
  });
});

describe("explainFailureContext", () => {
  it("names the explained card and its conversation", () => {
    const ctx = explainFailureContext("c_1", "Explain: question card", "model down", "card:k_1");
    expect(ctx).toMatchObject({ surface: "explain", message: "model down", conversation: { id: "c_1" } });
    expect(ctx.details).toEqual({ "Page or section": "Explain: question card", Explained: "card:k_1" });
  });
});

describe("Explain", () => {
  // The button and its block, as a card or step draws them: one control, the block after the button.
  function Pair(props: { id: string; text: () => string }): JSX.Element {
    const control = createExplain(() => "c_x", () => props.id, props.text);
    return [
      createComponent(ExplainButton, { control, class: "mine" }),
      createComponent(ExplainOpen, { control, conversation: "c_x", id: props.id, area: "Explain: card", text: props.text }),
    ];
  }
  const draw = (id: string, text: () => string = () => "card text") => mount(() => createComponent(Pair, { id, text }));

  it("is a small ? icon with a name that says what pressing it does", () => {
    const host = draw("card:icon");
    const b = button(host, "explain");
    expect(b?.classList.contains("ui-icon-button")).toBe(true);
    expect(b?.textContent).toBe("");
    expect(b?.querySelector('[data-icon="circle-help"]')).not.toBeNull();
    expect(b?.getAttribute("aria-label")).toBe("Explain this in plain words");
    expect(b?.getAttribute("title")).toBe("Explain this in plain words");
    expect(b?.hasAttribute("aria-controls")).toBe(false);
    b?.click();
    expect(b?.getAttribute("aria-label")).toBe("Hide explanation");
    expect(b?.getAttribute("aria-controls")).toBe(host.querySelector("[data-explain-block]")?.id);
  });

  it("shows a loader, then the answer, asking once however often it is shown", async () => {
    const d = deferred<string>();
    explainCard.mockReturnValue(d.promise);
    const host = draw("card:done");
    expect(host.querySelector("[data-explain]")?.classList.contains("mine")).toBe(true);
    expect(host.querySelector("[data-explain-block]")).toBeNull();
    expect(button(host, "explain")?.getAttribute("aria-expanded")).toBe("false");
    button(host, "explain")?.click();
    await settle();
    expect(host.querySelector("[data-explain-block]")?.getAttribute("data-explain-state")).toBe("loading");
    expect(button(host, "explain")?.getAttribute("aria-expanded")).toBe("true");
    d.resolve("It asks which style you prefer.");
    await settle();
    const block = host.querySelector("[data-explain-block]");
    expect(block?.getAttribute("data-explain-state")).toBe("done");
    expect(block?.textContent).toContain("It asks which style you prefer.");
    expect(explainCard).toHaveBeenCalledWith("c_x", "card text");
    button(host, "explain-hide")?.click();
    expect(host.querySelector("[data-explain-block]")).toBeNull();
    button(host, "explain")?.click();
    await settle();
    expect(host.querySelector("[data-explain-block]")?.textContent).toContain("It asks which style you prefer.");
    button(host, "explain")?.click();
    expect(host.querySelector("[data-explain-block]")).toBeNull();
    expect(explainCard).toHaveBeenCalledTimes(1);
  });

  it("says a failure with Try again, which asks again, and Investigate", async () => {
    explainCard.mockRejectedValueOnce(new Error("model down")).mockResolvedValueOnce("Now fine");
    startConversation.mockResolvedValue("c_new");
    const host = draw("card:failed");
    button(host, "explain")?.click();
    await settle();
    expect(host.querySelector("[data-explain-block]")?.getAttribute("data-explain-state")).toBe("failed");
    expect(host.querySelector('[role="alert"]')?.textContent).toContain("model down");
    button(host, "investigate")?.click();
    await settle();
    expect(startConversation.mock.calls[0]?.[1]).toContain("card:failed");
    expect(button(host, "explain-retry")?.textContent).toBe("Try again");
    button(host, "explain-retry")?.click();
    await settle();
    expect(explainCard).toHaveBeenCalledTimes(2);
    expect(host.querySelector("[data-explain-block]")?.textContent).toContain("Now fine");
  });
});
