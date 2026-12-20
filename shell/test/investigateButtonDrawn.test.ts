// @vitest-environment jsdom
// The Investigate button (ui/InvestigateButton.tsx), drawn: busy while it starts, a failed start said
// for a few seconds, and the page, section or dialog's error sent with its context.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const startConversation = vi.hoisted(() => vi.fn<(workspace: string | null, text: string) => Promise<string>>());
const navigate = vi.hoisted(() => vi.fn<(href: string) => void>());
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), startConversation }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate, framedWorkspace: () => "dev" }));

import { InvestigateButton, InvestigateError } from "../src/ui/InvestigateButton";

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
