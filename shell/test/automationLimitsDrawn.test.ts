// @vitest-environment jsdom
// Settings › General › Automations, drawn: the two counts as saved, with their ranges said; a
// number sent at once when its field is left, its own field alone; one out of range said under the
// field and not sent; a refusal of the server's said under the rows, the field back on what is saved,
// each setting's refusal apart; saves sent one at a time, a choice made meanwhile kept.

import type { GeneralSettingsView } from "@bindings/GeneralSettingsView";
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

import { loadGeneral } from "../src/state/generalSettings";
import { AutomationLimits } from "../src/ui/settings/AutomationLimits";

const DEFAULTS: GeneralSettingsView = {
  newWorkspacesFolder: null,
  defaultNewWorkspacesFolder: "/h/Papote",
  autoTitle: true,
  autoTitleModel: { kind: "tier", tier: "fast" },
  automationConcurrency: 2,
  automationRunsKept: 5,
};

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

function field(host: ParentNode, setting: string): HTMLInputElement {
  const el = host.querySelector(`[data-setting="${setting}"]`);
  if (!(el instanceof HTMLInputElement)) throw new Error(`missing ${setting}`);
  return el;
}

/** The person types `text` in the field and leaves it. */
function commit(input: HTMLInputElement, text: string): void {
  input.value = text;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  input.dispatchEvent(new Event("change", { bubbles: true }));
}

const sets = () => request.mock.calls.filter(([method]) => method === "general.set").map(([, params]) => params);

/** The card over `saved`, the server's view; `general.set` answers the view with the patch applied. */
async function mount(saved: GeneralSettingsView = DEFAULTS): Promise<HTMLElement> {
  let view = saved;
  handlers.set("general.get", () => view);
  handlers.set("general.set", (patch) => {
    view = { ...view, ...patch };
    return view;
  });
  await loadGeneral();
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(AutomationLimits, {}), host);
  await settle();
  return host;
}

describe("Automations", () => {
  it("draws the two counts as saved, each named and its range said", async () => {
    const host = await mount({ ...DEFAULTS, automationConcurrency: 3, automationRunsKept: 12 });
    expect(host.querySelector("h2")?.textContent).toBe("Automations");
    const runs = field(host, "automationConcurrency");
    expect(runs.value).toBe("3");
    expect(document.getElementById(runs.getAttribute("aria-labelledby") ?? "")?.textContent).toBe("Runs at once");
    expect(document.getElementById(runs.getAttribute("aria-describedby") ?? "")?.textContent).toContain("1 to 8, across all of Papote; 2 by default.");
    const kept = field(host, "automationRunsKept");
    expect(kept.value).toBe("12");
    expect(document.getElementById(kept.getAttribute("aria-labelledby") ?? "")?.textContent).toBe("Runs kept per automation");
    expect(document.getElementById(kept.getAttribute("aria-describedby") ?? "")?.textContent).toContain("1 to 50; 5 by default.");
  });

  it("sends a number when its field is left, its own field alone, and shows it", async () => {
    const host = await mount();
    commit(field(host, "automationConcurrency"), "8");
    await settle();
    expect(sets()).toEqual([{ automationConcurrency: 8 }]);
    expect(field(host, "automationConcurrency").value).toBe("8");
    commit(field(host, "automationRunsKept"), " 50 ");
    await settle();
    expect(sets().at(-1)).toEqual({ automationRunsKept: 50 });
    expect(field(host, "automationRunsKept").value).toBe("50");
    expect(host.querySelector("[data-save-error]")).toBeNull();
  });

  it("sends nothing for the number already saved", async () => {
    const host = await mount();
    commit(field(host, "automationConcurrency"), "2");
    await settle();
    expect(sets()).toEqual([]);
  });

  it("says a number out of range under its field and sends nothing", async () => {
    const host = await mount();
    for (const bad of ["9", "0", "2.5", "many", ""]) {
      commit(field(host, "automationConcurrency"), bad);
      await settle();
      const input = field(host, "automationConcurrency");
      expect(input.getAttribute("aria-invalid")).toBe("true");
      const error = document.getElementById("automationConcurrency-error");
      expect(error?.textContent).toBe("Enter a whole number from 1 to 8. It stays 2 until then.");
      expect(input.getAttribute("aria-describedby")).toContain("automationConcurrency-error");
    }
    commit(field(host, "automationRunsKept"), "51");
    await settle();
    expect(document.getElementById("automationRunsKept-error")?.textContent).toBe("Enter a whole number from 1 to 50. It stays 5 until then.");
    expect(sets()).toEqual([]);
    // A number of the range clears it.
    commit(field(host, "automationConcurrency"), "4");
    await settle();
    expect(document.getElementById("automationConcurrency-error")).toBeNull();
    expect(sets()).toEqual([{ automationConcurrency: 4 }]);
  });

  it("says the server's refusal under the rows and puts the field back on what is saved", async () => {
    const host = await mount();
    handlers.set("general.set", () => { throw new RpcFailure({ code: codes.invalidParams, message: "automationConcurrency must be 1 to 8." }); });
    commit(field(host, "automationConcurrency"), "7");
    await settle();
    const error = host.querySelector("[data-save-error]");
    expect(error?.getAttribute("role")).toBe("alert");
    expect(error?.textContent).toBe("automationConcurrency must be 1 to 8.");
    expect(field(host, "automationConcurrency").value).toBe("2");
  });

  /** `general.set` held until `release` is called with its index; answers the server's view then. */
  function holdSets(saved: GeneralSettingsView = DEFAULTS) {
    let view = saved;
    const held: { patch: Record<string, unknown>; done: () => void }[] = [];
    handlers.set("general.set", (patch) => new Promise((resolve) => {
      held.push({
        patch,
        done: () => {
          view = { ...view, ...patch };
          resolve(view);
        },
      });
    }));
    return held;
  }

  it("sends the second field's save only once the first is answered, so both numbers stay", async () => {
    const host = await mount();
    const held = holdSets();
    commit(field(host, "automationConcurrency"), "8");
    commit(field(host, "automationRunsKept"), "50");
    await settle();
    expect(sets()).toEqual([{ automationConcurrency: 8 }]);
    expect(field(host, "automationRunsKept").value).toBe("50");
    held[0]?.done();
    await settle();
    expect(sets()).toEqual([{ automationConcurrency: 8 }, { automationRunsKept: 50 }]);
    held[1]?.done();
    await settle();
    expect(field(host, "automationConcurrency").value).toBe("8");
    expect(field(host, "automationRunsKept").value).toBe("50");
    expect(host.querySelector("section")?.getAttribute("aria-busy")).toBe("false");
  });

  it("keeps a choice made while its save is pending, even back to the saved number", async () => {
    const host = await mount();
    const held = holdSets();
    commit(field(host, "automationConcurrency"), "5");
    await settle();
    expect(field(host, "automationConcurrency").value).toBe("5");
    commit(field(host, "automationConcurrency"), "2");
    await settle();
    expect(field(host, "automationConcurrency").value).toBe("2");
    held[0]?.done();
    await settle();
    // The first answer does not show its 5 over the later choice.
    expect(field(host, "automationConcurrency").value).toBe("2");
    held[1]?.done();
    await settle();
    expect(sets()).toEqual([{ automationConcurrency: 5 }, { automationConcurrency: 2 }]);
    expect(field(host, "automationConcurrency").value).toBe("2");
  });

  it("keeps each setting's refusal apart: another setting's save does not clear it", async () => {
    const host = await mount();
    let fail = true;
    handlers.set("general.set", (patch) => {
      if (fail && "automationConcurrency" in patch) throw new RpcFailure({ code: codes.invalidParams, message: "concurrency refused" });
      return { ...DEFAULTS, ...patch };
    });
    commit(field(host, "automationConcurrency"), "7");
    await settle();
    commit(field(host, "automationRunsKept"), "9");
    await settle();
    const errors = [...host.querySelectorAll("[data-save-error]")];
    expect(errors.map((e) => [e.getAttribute("data-save-error"), e.textContent])).toEqual([["automationConcurrency", "concurrency refused"]]);
    expect(field(host, "automationRunsKept").value).toBe("9");
    fail = false;
    commit(field(host, "automationConcurrency"), "3");
    await settle();
    expect(host.querySelector("[data-save-error]")).toBeNull();
  });
});
