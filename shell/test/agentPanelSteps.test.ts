// @vitest-environment jsdom
// The agent chip's panel as it opens from the dock's chip: narrow in a small window (one step at a
// time, Escape back one step then closed, focus on the back arrow and back on the row), wide in a
// roomy one (Auto clears the effort), following the window as it is resized, a provider picked keeping or replacing the model as `applyPatch` does, and
// an agent picked noted in Recently used.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { ModelOption } from "@bindings/ModelOption";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const request = vi.hoisted(() => vi.fn(() => new Promise(() => undefined)));
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, { request });
  return real;
});
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "loading", data: undefined, error: null }),
}));

import { setChoices } from "../src/state/choices";
import { applyPatch, type Pame } from "../src/state/pame";
import { forgetRecentAgents, recentAgentsOf } from "../src/state/recentAgents";
import { AgentChip } from "../src/ui/dock/AgentChip";

const model = (id: string): ModelOption => ({ id, label: id.toUpperCase(), takesEffort: true, takesImages: true, defaultEffort: "high" });
const OPTIONS: ChoiceOptions = {
  agents: [{ name: "assistant", label: "Assistant" }, { name: "writer", label: "Writer" }],
  providers: [
    { id: "anthropic", label: "Anthropic", kind: "api", reason: null, defaultModel: "m", models: [model("m"), model("n")] },
    { id: "ollama", label: "Ollama", kind: "api", reason: null, defaultModel: "q", models: [model("q")] },
  ],
};

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});
beforeEach(() => { localStorage.clear(); forgetRecentAgents(); setChoices({ status: "ready", error: null, options: OPTIONS }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; request.mockClear(); windowOf(1024, 768); });

/** The window's size, as the panel reads it. */
function windowOf(width: number, height = 800) {
  Object.defineProperty(window, "innerWidth", { configurable: true, value: width });
  Object.defineProperty(window, "innerHeight", { configurable: true, value: height });
}

/** A chip in the dock (an `aside`) of a window `width` px wide, its value changed as the New-conversation form changes it. */
function mount(width: number, start: Partial<Pame> = {}) {
  windowOf(width);
  const region = document.createElement("aside");
  region.getBoundingClientRect = () => DOMRect.fromRect({ x: 0, y: 0, width: 360, height: 800 });
  document.body.append(region);
  const [value, setValue] = createSignal<Pame>({ agent: "assistant", provider: "anthropic", model: "n", effort: "low", ...start });
  const sent: ChoicePatch[] = [];
  dispose = render(() => createComponent(AgentChip, {
    get value() { return value(); }, workspace: "dev", panelId: "pame-t",
    onChoose: (patch: ChoicePatch) => { sent.push(patch); setValue(applyPatch(OPTIONS, value(), patch)); return Promise.resolve(); },
  }), region);
  const q = (sel: string) => document.querySelector<HTMLElement>(sel);
  const press = (key: string) => { (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true })); };
  return { q, press, sent, value };
}

describe("the narrow panel, in a small window", () => {
  it("opens on the summary, steps to a list, goes on to the models after a provider, and back on Escape", async () => {
    const { q, press, sent, value } = mount(700);
    q('[data-action="agent-chip"]')?.click();
    await vi.waitFor(() => { expect(q('[data-pp-panel="narrow"] [data-pp="summary"]')).not.toBeNull(); });
    expect(q('[data-pp="foot"]')).not.toBeNull();
    expect(q('[data-pp-open="model"]')?.getAttribute("aria-label")).toBe("Model: N. Change");

    q('[data-pp-open="provider"]')?.click();
    await vi.waitFor(() => { expect(document.activeElement?.hasAttribute("data-pp-back")).toBe(true); });
    expect(q('[data-pp-step="provider"]')).not.toBeNull();
    expect(q('[data-pp="foot"]')).toBeNull();

    // Ollama does not offer N: the model becomes its default, and the Model step opens on it.
    q('[data-pp-choices="provider"] [data-value="ollama"]')?.click();
    await vi.waitFor(() => { expect(q('[data-pp-step="model"]')).not.toBeNull(); });
    expect(sent).toEqual([{ provider: "ollama" }]);
    expect([value().provider, value().model, value().effort]).toEqual(["ollama", "q", "low"]);
    expect(q('[data-pp="model-provider"]')?.textContent).toBe("Ollama");
    expect(q('[data-pp-choices="model"] [aria-selected="true"]')?.getAttribute("data-value")).toBe("q");
    await vi.waitFor(() => { expect(document.activeElement?.hasAttribute("data-pp-back")).toBe(true); });

    // Escape goes back one step, focus on the row that opened it; then it closes.
    press("Escape");
    await vi.waitFor(() => { expect(document.activeElement?.getAttribute("data-pp-open")).toBe("model"); });
    expect(q('[data-overlay="popover"]')).not.toBeNull();
    press("Escape");
    await vi.waitFor(() => { expect(q('[data-overlay="popover"]')).toBeNull(); });

    // Opened again, it starts on the summary.
    q('[data-action="agent-chip"]')?.click();
    await vi.waitFor(() => { expect(q('[data-pp="summary"]')).not.toBeNull(); });
  });

  it("returns to the summary after an agent or a model, notes the agent in Recently used, and the back arrow returns without a pick", async () => {
    const { q, sent } = mount(340);
    q('[data-action="agent-chip"]')?.click();
    await vi.waitFor(() => { expect(q('[data-pp-open="agent"]')).not.toBeNull(); });
    q('[data-pp-open="agent"]')?.click();
    await vi.waitFor(() => { expect(q('[data-pp-step="agent"]')).not.toBeNull(); });
    q('[data-pp-choices="agent"] [data-value="writer"]')?.click();
    await vi.waitFor(() => { expect(document.activeElement?.getAttribute("data-pp-open")).toBe("agent"); });
    expect(sent).toEqual([{ agent: "writer" }]);
    expect(recentAgentsOf("dev")).toEqual(["writer"]);

    q('[data-pp-open="model"]')?.click();
    await vi.waitFor(() => { expect(q('[data-pp-step="model"]')).not.toBeNull(); });
    q('[data-pp-choices="model"] [data-value="m"]')?.click();
    await vi.waitFor(() => { expect(q('[data-pp="summary"]')).not.toBeNull(); });
    expect(sent.at(-1)).toEqual({ model: "m" });

    q('[data-pp-open="provider"]')?.click();
    await vi.waitFor(() => { expect(q("[data-pp-back]")).not.toBeNull(); });
    q("[data-pp-back]")?.click();
    await vi.waitFor(() => { expect(document.activeElement?.getAttribute("data-pp-open")).toBe("provider"); });
    expect(sent).toHaveLength(2);
  });
});

describe("the wide panel, in a roomy window", () => {
  it("opens wide from the dock's chip, and follows the window as it is resized", async () => {
    const { q } = mount(1280);
    q('[data-action="agent-chip"]')?.click();
    await vi.waitFor(() => { expect(q('[data-pp-panel="wide"] [data-pp="provider"]')).not.toBeNull(); });
    windowOf(700);
    window.dispatchEvent(new Event("resize"));
    await vi.waitFor(() => { expect(q('[data-pp-panel="narrow"] [data-pp="summary"]')).not.toBeNull(); });
    windowOf(1280, 340);
    window.dispatchEvent(new Event("resize"));
    await vi.waitFor(() => { expect(q('[data-pp-panel="narrow"]')).not.toBeNull(); });
  });

  it("shows the three columns over the foot, and Auto clears the effort", async () => {
    const { q, sent, value } = mount(1000);
    q('[data-action="agent-chip"]')?.click();
    await vi.waitFor(() => { expect(q('[data-pp-panel="wide"]')).not.toBeNull(); });
    for (const column of ["agent", "provider", "model"]) expect(q(`[data-pp="${column}"]`)).not.toBeNull();
    expect(q('[data-pp="model-count"]')?.textContent).toBe("2 models");
    q('[data-pp-choices="effort"] [data-value="auto"]')?.click();
    await vi.waitFor(() => { expect(sent).toEqual([{ effort: null }]); });
    expect(value().effort).toBeNull();
    expect(q('[data-pp-choices="effort"] [data-value="auto"]')?.getAttribute("aria-pressed")).toBe("true");
    const idle = () => vi.waitFor(() => { expect(q('[data-pp-layout][aria-busy="true"]')).toBeNull(); });
    // Each provider that does not offer the current model gives its default.
    await idle();
    q('[data-pp-choices="provider"] [data-value="ollama"]')?.click();
    await vi.waitFor(() => { expect(value().provider).toBe("ollama"); });
    await idle();
    q('[data-pp-choices="provider"] [data-value="anthropic"]')?.click();
    await vi.waitFor(() => { expect(value().provider).toBe("anthropic"); });
    expect(value().model).toBe("m");
  });

  it("says a choice that failed in the foot", async () => {
    windowOf(1280);
    const region = document.createElement("main");
    document.body.append(region);
    dispose = render(() => createComponent(AgentChip, {
      value: { agent: "assistant", provider: "anthropic", model: "m", effort: null }, workspace: "dev", panelId: "pame-f",
      onChoose: () => Promise.reject(new Error("refused")),
    }), region);
    document.querySelector<HTMLElement>('[data-action="agent-chip"]')?.click();
    await vi.waitFor(() => { expect(document.querySelector('[data-pp-choices="effort"]')).not.toBeNull(); });
    document.querySelector<HTMLElement>('[data-pp-choices="effort"] [data-value="max"]')?.click();
    await vi.waitFor(() => { expect(document.querySelector("[data-pp-error]")?.textContent).toBe("refused"); });
  });
});
