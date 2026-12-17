// @vitest-environment jsdom
// Settings › General › Auto title, drawn: a failed read and its Try again; the switch and the
// model select as saved; the select off with the switch; a change sent at once, its own field
// alone; a refused model said under the rows, the select back on what is saved; a saved model no
// provider offers kept in the list.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { GeneralSettingsView } from "@bindings/GeneralSettingsView";
import type { ModelOption } from "@bindings/ModelOption";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";

type Handler = (params: Record<string, unknown>) => unknown;
const handlers = vi.hoisted(() => new Map<string, Handler>());
const request = vi.hoisted(() => vi.fn((method: string, params: Record<string, unknown>) => {
  const h = handlers.get(method);
  return h ? Promise.resolve().then(() => h(params)) : Promise.reject(new Error(`no ${method}`));
}));
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, { request });
  return real;
});

import { modelKey } from "../src/state/autoTitle";
import { setChoices } from "../src/state/choices";
import { loadGeneral } from "../src/state/generalSettings";
import { AutoTitle } from "../src/ui/settings/AutoTitle";

const DEFAULTS: GeneralSettingsView = {
  newWorkspacesFolder: null,
  defaultNewWorkspacesFolder: "/h/Papote",
  autoTitle: true,
  autoTitleModel: { kind: "tier", tier: "fast" },
  automationConcurrency: 2,
  automationRunsKept: 5,
};
const model = (id: string, label: string): ModelOption => ({ id, label, takesEffort: true, takesImages: true, defaultEffort: null });
const OPTIONS: ChoiceOptions = {
  agents: [],
  providers: [{ id: "anthropic", label: "Anthropic", kind: "api", reason: null, defaultModel: "claude-sonnet-5-5", models: [model("claude-sonnet-5-5", "Sonnet 5.5"), model("claude-haiku-4-5", "Haiku 4.5")] }],
};
const HAIKU = { kind: "exact", provider: "anthropic", model: "claude-haiku-4-5" } as const;

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  handlers.clear();
  request.mockClear();
});

async function settle(): Promise<void> {
  for (let i = 0; i < 10; i += 1) await Promise.resolve();
  await new Promise((r) => setTimeout(r, 0));
}

function q(host: ParentNode, sel: string): HTMLElement {
  const el = host.querySelector(sel);
  if (!(el instanceof HTMLElement)) throw new Error(`missing ${sel}`);
  return el;
}

function selectOf(host: ParentNode): HTMLSelectElement {
  const el = q(host, '[data-setting="autoTitleModel"]');
  if (!(el instanceof HTMLSelectElement)) throw new Error("the model is not a select");
  return el;
}

function pick(select: HTMLSelectElement, value: string): void {
  select.value = value;
  select.dispatchEvent(new Event("change", { bubbles: true }));
}

/** The card over `saved`, the server's view; `general.set` answers the view with the patch applied. */
async function mount(saved: GeneralSettingsView = DEFAULTS, options: ChoiceOptions | null = OPTIONS): Promise<HTMLElement> {
  let view = saved;
  setChoices({ status: "ready", error: null, options });
  handlers.set("general.get", () => view);
  handlers.set("general.set", (patch) => {
    view = { ...view, ...patch };
    return view;
  });
  await loadGeneral();
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(AutoTitle, {}), host);
  await settle();
  return host;
}

describe("Auto title", () => {
  // First: the settings were never read, so a failed read is all there is to show.
  it("says a failed read and reads again from Try again", async () => {
    handlers.set("general.get", () => { throw new Error("the server is away"); });
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(AutoTitle, {}), host);
    await settle();
    expect(q(host, '[role="alert"]').textContent).toBe("Could not read this setting: the server is away");
    expect(host.querySelector('[data-setting="autoTitle"]')).toBeNull();
    handlers.set("general.get", () => DEFAULTS);
    q(host, '[data-action="retry-auto-title"]').click();
    await settle();
    expect(host.querySelector('[role="alert"]')).toBeNull();
    expect(q(host, '[data-setting="autoTitle"]').getAttribute("aria-checked")).toBe("true");
  });

  it("draws the switch on and the select on Fast, the tiers then the offered models", async () => {
    const host = await mount();
    const toggle = q(host, '[data-setting="autoTitle"]');
    expect(toggle.getAttribute("role")).toBe("switch");
    expect(toggle.getAttribute("aria-label")).toBe("Name new conversations automatically");
    expect(q(host, "#at-switch-hint").textContent).toBe("After the first message, a small, cheap model suggests a short title.");
    const select = selectOf(host);
    expect(select.disabled).toBe(false);
    expect(select.value).toBe("tier:fast");
    expect([...select.options].map((o) => o.label)).toEqual(["Fast (default)", "Balanced", "Best", "Anthropic: Sonnet 5.5", "Anthropic: Haiku 4.5"]);
    expect([...select.querySelectorAll("optgroup")].map((g) => g.label)).toEqual(["Tier", "Exact model"]);
  });

  it("offers the tiers alone while the providers' models are not known", async () => {
    const host = await mount(DEFAULTS, null);
    expect([...selectOf(host).options].map((o) => o.value)).toEqual(["tier:fast", "tier:balanced", "tier:best"]);
  });

  it("turns the switch off at once, and the select with it", async () => {
    const host = await mount();
    q(host, '[data-setting="autoTitle"]').click();
    await settle();
    expect(request).toHaveBeenLastCalledWith("general.set", { autoTitle: false });
    expect(q(host, '[data-setting="autoTitle"]').getAttribute("aria-checked")).toBe("false");
    expect(selectOf(host).disabled).toBe(true);
    q(host, '[data-setting="autoTitle"]').click();
    await settle();
    expect(request).toHaveBeenLastCalledWith("general.set", { autoTitle: true });
    expect(selectOf(host).disabled).toBe(false);
  });

  it("ignores a second press while the first is on its way", async () => {
    const host = await mount();
    const toggle = q(host, '[data-setting="autoTitle"]');
    toggle.click();
    toggle.click();
    await settle();
    expect(request.mock.calls.filter(([method]) => method === "general.set")).toEqual([["general.set", { autoTitle: false }]]);
    expect(toggle.getAttribute("aria-checked")).toBe("false");
  });

  it("sends the model picked, a tier or an exact one, its field alone", async () => {
    const host = await mount();
    pick(selectOf(host), "tier:best");
    await settle();
    expect(request).toHaveBeenLastCalledWith("general.set", { autoTitleModel: { kind: "tier", tier: "best" } });
    pick(selectOf(host), modelKey(HAIKU));
    await settle();
    expect(request).toHaveBeenLastCalledWith("general.set", { autoTitleModel: HAIKU });
    expect(selectOf(host).value).toBe(modelKey(HAIKU));
    expect(host.querySelector("[data-save-error]")).toBeNull();
  });

  it("says a refused model under the rows and puts the select back on what is saved", async () => {
    const host = await mount({ ...DEFAULTS, autoTitleModel: { kind: "tier", tier: "balanced" } });
    handlers.set("general.set", () => { throw new RpcFailure({ code: codes.invalidParams, message: "No provider offers anthropic/claude-haiku-4-5 now." }); });
    pick(selectOf(host), modelKey(HAIKU));
    await settle();
    const error = q(host, "[data-save-error]");
    expect(error.getAttribute("role")).toBe("alert");
    expect(error.textContent).toBe("No provider offers anthropic/claude-haiku-4-5 now.");
    expect(selectOf(host).value).toBe("tier:balanced");
    // The next change clears it.
    handlers.set("general.set", () => ({ ...DEFAULTS, autoTitleModel: { kind: "tier", tier: "best" } }));
    pick(selectOf(host), "tier:best");
    await settle();
    expect(host.querySelector("[data-save-error]")).toBeNull();
    expect(selectOf(host).value).toBe("tier:best");
  });

  it("keeps a saved model no provider offers in the list, marked", async () => {
    const gone = { kind: "exact", provider: "mistral", model: "mistral-tiny" } as const;
    const host = await mount({ ...DEFAULTS, autoTitleModel: gone });
    const select = selectOf(host);
    expect(select.value).toBe(modelKey(gone));
    expect(select.selectedOptions[0]?.label).toBe("Mistral: mistral-tiny (not offered now)");
  });
});
