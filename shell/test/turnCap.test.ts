// @vitest-environment jsdom
// Settings › This workspace › Per-turn cap, on the shared limit form (TurnCap.tsx): a field left
// sends what changed and says so; a refused value is shown on its field and announced, and nothing
// is sent; the unit and the status bar's line count in the locale's plural forms.

import type { Workspace } from "@bindings/Workspace";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { leave, press, typeIn } from "./fieldKeys";

const setSettings = vi.hoisted(() => vi.fn<(workspace: string, patch: unknown) => Promise<void>>(() => Promise.resolve()));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), setSettings }));

import { TurnCap } from "../src/ui/settings/TurnCap";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setSettings.mockClear();
});

function mount(steps: number, cost = 2) {
  const workspace = { slug: "a", name: "Docs", settings: { maxStepsPerTurn: steps, maxCostPerTurn: cost } } as unknown as Workspace;
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(TurnCap, { workspace }), host);
  const field = (key: string) => {
    const el = host.querySelector(`input[data-setting="${key}"]`);
    if (!(el instanceof HTMLInputElement)) throw new Error(`no field ${key}`);
    return el;
  };
  const type = (key: string, text: string) => { typeIn(field(key), text); };
  const status = () => host.querySelector("output[data-save-status]")?.textContent;
  return { host, field, type, status };
}

describe("the per-turn cap", () => {
  it("sends the changed limit once the field is left, then says it saved", async () => {
    const { field, type, status } = mount(30);
    type("maxStepsPerTurn", "40");
    leave(field("maxStepsPerTurn"));
    await vi.waitFor(() => { expect(status()).toBe("Saved."); });
    expect(setSettings.mock.calls).toEqual([["a", { maxStepsPerTurn: 40 }]]);
  });

  it("saves 0 for both limits, each on its own: no cap", async () => {
    const { host, field, type } = mount(30);
    type("maxStepsPerTurn", "0");
    press(field("maxStepsPerTurn"), "Enter");
    type("maxCostPerTurn", "0");
    leave(field("maxCostPerTurn"));
    await vi.waitFor(() => { expect(setSettings.mock.calls).toEqual([["a", { maxStepsPerTurn: 0 }], ["a", { maxCostPerTurn: 0 }]]); });
    expect(host.querySelector("#steps-error")).toBeNull();
    expect(host.querySelector("#cost-error")).toBeNull();
  });

  it("announces a refused value on its field and sends nothing", async () => {
    const { host, field, type } = mount(30);
    type("maxStepsPerTurn", "-1");
    leave(field("maxStepsPerTurn"));
    const error = await vi.waitFor(() => {
      const el = host.querySelector("#steps-error");
      if (el === null) throw new Error("no error yet");
      return el;
    });
    expect(setSettings).not.toHaveBeenCalled();
    expect(error.getAttribute("role")).toBe("alert");
    expect(field("maxStepsPerTurn").getAttribute("aria-describedby")).toBe("steps-hint steps-error");
  });

  it("takes 0 in the steps field and says 0 is no cap, the default", () => {
    const { host } = mount(30);
    expect(host.querySelector('input[data-setting="maxStepsPerTurn"]')?.getAttribute("min")).toBe("0");
    expect(host.querySelector("#steps-hint")?.textContent).toContain("0 means no cap, the default");
    expect(host.querySelector("#cost-hint")?.textContent).toContain("0 means no cap, the default");
  });

  it("counts one step as one", () => {
    const { host } = mount(1);
    expect(host.querySelector('label:has(input[data-setting="maxStepsPerTurn"])')?.textContent).toContain("step");
    expect(host.textContent).toContain("Per-turn cap: 1 step ·");
  });

  it("shows both at 0 as unlimited, never 0 steps or $0.00", () => {
    const { host } = mount(0, 0);
    const text = host.textContent;
    expect(text).toContain("Per-turn cap: unlimited");
    expect(host.querySelector("[data-cap-reached]")?.textContent).toContain("runs uncapped");
    expect(text).not.toContain("0 steps");
    expect(text).not.toContain("$0.00");
  });

  it("names the one limit that caps when the other is 0", () => {
    const steps = mount(40, 0);
    expect(steps.host.textContent).toContain("Per-turn cap: 40 steps · no cost limit");
    expect(steps.host.querySelector("[data-cap-reached]")?.textContent).toBe("When it is reached: Continue once allows another 40 steps; Stop ends the turn.");
    dispose?.();
    document.body.innerHTML = "";
    const cost = mount(0, 2);
    expect(cost.host.textContent).toContain("Per-turn cap: no step limit · $2.00");
    expect(cost.host.querySelector("[data-cap-reached]")?.textContent).toContain("allows another $2.00 or 2 % of the plan;");
  });

  it("says the cost field counts dollars or percent of the plan's window, and takes decimals", () => {
    const { host } = mount(30, 5);
    const field = host.querySelector('input[data-setting="maxCostPerTurn"]');
    expect(field?.getAttribute("inputmode")).toBe("decimal");
    expect(field?.getAttribute("step")).toBe("any");
    expect(field?.getAttribute("aria-label")).toContain("percent of the plan's 5-hour window");
    expect(host.querySelector("#cost-hint")?.textContent).toContain("5 means $5.00 or 5 % of the plan");
    expect(host.querySelector('label:has(input[data-setting="maxCostPerTurn"])')?.textContent).toContain("$ or %");
    expect(host.querySelector('input[data-setting="maxStepsPerTurn"]')?.getAttribute("inputmode")).toBe("numeric");
  });
});
