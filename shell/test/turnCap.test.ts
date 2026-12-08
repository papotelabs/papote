// @vitest-environment jsdom
// Settings › This workspace › Per-turn cap, on the shared limit form (TurnCap.tsx): Save sends what
// changed and says so; a refused value is shown on its field and announced, and nothing is sent;
// the unit and the status bar's line count in the locale's plural forms.

import type { Workspace } from "@bindings/Workspace";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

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

async function settle(): Promise<void> {
  for (let i = 0; i < 10; i += 1) await Promise.resolve();
}

function mount(steps: number) {
  const workspace = { slug: "a", name: "Docs", settings: { maxStepsPerTurn: steps, maxCostPerTurn: 2 } } as unknown as Workspace;
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(TurnCap, { workspace }), host);
  const type = (key: string, text: string) => {
    const el = host.querySelector(`input[data-setting="${key}"]`);
    if (!(el instanceof HTMLInputElement)) throw new Error(`no field ${key}`);
    el.value = text;
    el.dispatchEvent(new InputEvent("input", { bubbles: true }));
  };
  const save = () => { host.querySelector("form")?.requestSubmit(); };
  return { host, type, save };
}

describe("the per-turn cap", () => {
  it("sends the changed limit, then says it saved", async () => {
    const { host, type, save } = mount(30);
    type("maxStepsPerTurn", "40");
    save();
    await settle();
    expect(setSettings).toHaveBeenCalledWith("a", { maxStepsPerTurn: 40 });
    expect(host.querySelector("output")?.textContent).toBe("Saved.");
  });

  it("announces a refused value on its field and sends nothing", async () => {
    const { host, type, save } = mount(30);
    type("maxStepsPerTurn", "0");
    save();
    await settle();
    expect(setSettings).not.toHaveBeenCalled();
    const error = host.querySelector("#steps-error");
    expect(error?.getAttribute("role")).toBe("alert");
    expect(host.querySelector('input[data-setting="maxStepsPerTurn"]')?.getAttribute("aria-describedby")).toBe("steps-hint steps-error");
  });

  it("counts one step as one", () => {
    const { host } = mount(1);
    expect(host.querySelector('label:has(input[data-setting="maxStepsPerTurn"])')?.textContent).toContain("step");
    expect(host.textContent).toContain("Per-turn cap: 1 step ·");
  });
});
