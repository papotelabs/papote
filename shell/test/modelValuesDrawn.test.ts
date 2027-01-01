// @vitest-environment jsdom
// Values, never "default", where they are drawn: a conversation row's meta, an automated run's agent
// and model, the agent panel's effort hint, an agent's row in Settings › Agents and a prepared
// conversation's setup line.

import type { AgentDefaultView } from "@bindings/AgentDefaultView";
import type { AgentEntry } from "@bindings/AgentEntry";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { Conversation } from "@bindings/Conversation";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { conversation } from "./runningFixtures";

const request = vi.hoisted(() => vi.fn((...call: unknown[]) => {
  expect(Array.isArray(call)).toBe(true);
  return new Promise(() => undefined);
}));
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
import { approvalWords, chipApproval } from "../src/state/pame";
import { setLevelsState } from "../src/state/levels";
import { RunAgent } from "../src/ui/dock/AutomatedRun";
import { AgentPanel } from "../src/ui/dock/AgentPanel";
import { ConversationList } from "../src/ui/dock/Dock";
import { setupParts } from "../src/ui/settings/PreparedRow";
import { AgentRow } from "../src/ui/settings/AgentRow";

const options: ChoiceOptions = {
  agents: [{ name: "assistant", label: "Assistant" }],
  providers: [
    {
      id: "claude-code", label: "Claude Code", kind: "outside-agent", reason: null, defaultModel: "default",
      models: [
        { id: "default", label: "Default", takesEffort: true, takesImages: true, defaultEffort: "high" },
        { id: "claude-opus-5-5", label: "Opus 5.5", takesEffort: true, takesImages: true, defaultEffort: "high" },
      ],
    },
    {
      id: "demo", label: "Demo", kind: "demo", reason: null, defaultModel: "demo",
      models: [{ id: "demo", label: "Demo", takesEffort: false, takesImages: false, defaultEffort: null }],
    },
  ],
};

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setChoices({ status: "loading", error: null, options: null });
  setLevelsState({ status: "idle", workspace: null, levels: [], error: null });
});

function mount(view: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(view as () => Element, host);
  return host;
}
const ready = (): void => { setChoices({ status: "ready", error: null, options }); };
const asked = (c: Conversation, over: Partial<Conversation>): Conversation => ({ ...c, ...over });

describe("a conversation row's meta", () => {
  it("reads the agent, provider, model, effort and approval, and asks for the levels' names once", async () => {
    ready();
    const row = asked(conversation("c1", "dev", "done"), { provider: "claude-code", model: "claude-opus-5-5", effort: "low", approvalMode: "never" });
    const host = mount(() => createComponent(ConversationList, {
      list: { status: "ready", error: null, groups: [{ slug: "dev", name: "Dev", rows: [row] }] },
      frame: "dev", label: "Conversations", workspaceName: "Dev", onNew: () => undefined,
    }));
    // The state's line names the agent and the model; the effort and the approval level, and the
    // cost, are in the row's tooltip, after them.
    const who = host.querySelector<HTMLElement>('[data-part="row-who"]');
    expect([who?.querySelector('[data-part="row-agent"]')?.textContent, who?.querySelector('[data-part="row-model"]')?.textContent]).toEqual(["Assistant", "· Opus 5.5"]);
    expect(who?.textContent).not.toMatch(/default|Low/i);
    const tip = host.querySelector<HTMLElement>("[data-conversation]")?.title ?? "";
    expect(tip.split("\n")[0]).toMatch(/^Assistant · Opus 5\.5 · Low · /);
    expect(tip.split("\n")[1]).toMatch(/^Cost \$0\.00/);
    expect(tip).not.toMatch(/default/i);
    await Promise.resolve();
    expect(request).toHaveBeenCalledWith("settings.levels", { scope: { workspace: "dev" } });
  });

  it("does not ask for the levels again when they are loaded", () => {
    ready();
    setLevelsState({ status: "ready", workspace: "dev", levels: [], error: null });
    request.mockClear();
    mount(() => createComponent(ConversationList, {
      list: { status: "ready", error: null, groups: [{ slug: "dev", name: "Dev", rows: [conversation("c1", "dev", "done")] }] },
      frame: "dev", label: "Conversations", workspaceName: "Dev", onNew: () => undefined,
    }));
    expect(request).not.toHaveBeenCalledWith("settings.levels", expect.anything());
  });
});

describe("an automated run's agent", () => {
  it("names the model that ran the plan's, not Default", () => {
    ready();
    const run = asked(conversation("c1", "dev", "done"), {
      provider: "claude-code", model: "default", outsideSession: { provider: "claude-code", model: "claude-opus-5-5" },
    } as Partial<Conversation>);
    const host = mount(() => createComponent(RunAgent, { conversation: run }));
    expect(host.textContent).toBe("Assistant · Opus 5.5");
  });

  it("says the plan picks the model before any run", () => {
    ready();
    const run = asked(conversation("c1", "dev", "done"), { provider: "claude-code", model: "default" });
    const host = mount(() => createComponent(RunAgent, { conversation: run }));
    expect(host.textContent).toBe("Assistant · Claude Code's plan model");
  });
});

describe("the agent panel's effort", () => {
  const panel = (effort: "low" | null, model: string, provider = "claude-code") => mount(() => createComponent(AgentPanel, {
    id: "p", value: { agent: "assistant", provider, model, effort }, workspace: "dev", hasMessages: false,
    onChoose: () => Promise.resolve(), onLeave: () => undefined,
  }));

  const auto = (host: HTMLElement) => host.querySelector<HTMLButtonElement>('[data-pp-choices="effort"] [data-value="auto"]');

  it("names the level an unset effort runs at on Auto, pressed", () => {
    ready();
    const button = auto(panel(null, "claude-opus-5-5"));
    expect([button?.textContent, button?.getAttribute("aria-pressed")]).toEqual(["Auto (High)", "true"]);
  });

  it("leaves Auto unpressed once an effort is set", () => {
    ready();
    const host = panel("low", "claude-opus-5-5");
    expect(auto(host)?.getAttribute("aria-pressed")).toBe("false");
    expect(host.querySelector('[data-pp-choices="effort"] [data-value="low"]')?.getAttribute("aria-pressed")).toBe("true");
  });

  it("greys Effort for a model that takes none, Auto unnamed, and says why", () => {
    ready();
    const host = panel(null, "demo", "demo");
    expect([auto(host)?.textContent, auto(host)?.disabled]).toEqual(["Auto", true]);
    expect(host.querySelector('[data-pp="effort-off"]')?.textContent).toBe("This model has no effort setting.");
  });
});

describe("an approval level's words", () => {
  it("reads a level of the person's own as its id, even one named like an Object's key", () => {
    const own = approvalWords("constructor");
    expect([own.label, own.chip]).toEqual(["constructor", "constructor"]);
    expect(own.line).not.toBe("");
    expect(approvalWords("never").label).toBe("Never ask");
  });

  it("adds nothing to the chip for the default level, or none", () => {
    expect(chipApproval({ agent: "assistant", provider: "demo", model: "demo", effort: null })).toBeNull();
    expect(chipApproval({ agent: "assistant", provider: "demo", model: "demo", effort: null, approvalMode: "important-only" })).toBeNull();
    expect(chipApproval({ agent: "assistant", provider: "demo", model: "demo", effort: null, approvalMode: "mine" })).toBe("mine");
  });
});

describe("a prepared conversation's setup line", () => {
  it("names the Assistant when no agent is set, and the plan's model for the default", () => {
    expect(setupParts(undefined, options)).toEqual({ agent: "Assistant", run: "the workspace's defaults" });
    expect(setupParts({ provider: "claude-code", model: "default" }, options).run).toBe("Claude Code · Claude Code's plan model");
  });

  it("names a model set, with its effort, and a model alone as it is", () => {
    expect(setupParts({ agent: "assistant", provider: "claude-code", model: "claude-opus-5-5", effort: "low" }, options))
      .toEqual({ agent: "Assistant", run: "Claude Code · Opus 5.5 · Low" });
    expect(setupParts({ model: "odd" }, options).run).toBe("odd");
  });
});

describe("an agent's row in Settings › Agents", () => {
  const entry = (effort?: "medium"): AgentEntry => ({
    name: "papote", description: "", origin: { kind: "papote" }, effort, ignored: [], unmappedTools: [], disallowedTools: [],
  }) as unknown as AgentEntry;
  const view = { name: "papote", label: "Papote", default: null, defaultUnavailable: false, resolved: { provider: "claude-code", model: "default", effort: null } } as unknown as AgentDefaultView;
  const draw = (agent: AgentEntry, generalEffort: "low" | null) => mount(() => createComponent(AgentRow, {
    agent, defaults: view, pluginName: null, workspace: "dev", workspaceName: "Dev", inheritedApproval: "never", generalEffort, onSaved: () => undefined,
  }));

  it("says what a new conversation runs on in values, and names the level Not set follows", () => {
    ready();
    const host = draw(entry(), "low");
    expect(host.querySelector('[data-resolved=""]')?.textContent).toContain("Claude Code's plan model");
    expect(host.querySelector<HTMLSelectElement>('select[data-default-field="approval"]')?.options[0]?.textContent).toBe("Not set (Never ask)");
    expect(host.querySelector<HTMLSelectElement>('select[data-default-field="effort"]')?.options[0]?.textContent).toMatch(/^Not set/);
  });

  it("names, for an unset effort under a default of its own, the file's effort, else the general default's", () => {
    ready();
    const own = { ...view, default: { effort: "low" }, resolved: { ...view.resolved, effort: "low" } } as unknown as AgentDefaultView;
    const first = (agent: AgentEntry, general: "low" | null) => {
      const host = mount(() => createComponent(AgentRow, {
        agent, defaults: own, pluginName: null, workspace: "dev", workspaceName: "Dev", inheritedApproval: "never", generalEffort: general, onSaved: () => undefined,
      }));
      const text = host.querySelector<HTMLSelectElement>('select[data-default-field="effort"]')?.options[0]?.textContent;
      dispose?.();
      host.remove();
      return text;
    };
    expect(first(entry("medium"), "low")).toBe("Not set (Medium)");
    expect(first(entry(), "low")).toBe("Not set (Low)");
  });

  it("is closed until Details opens it, names a plugin's agent in words, and marks a default of its own and a shared tier warning", () => {
    ready();
    const lent = { ...entry("medium"), name: "wiki.page-writer", origin: { kind: "plugin", plugin: "wiki" } } as unknown as AgentEntry;
    const own = { ...view, name: lent.name, label: lent.name, default: { effort: "low" }, tier: { asked: "best", provider: "demo", used: null } } as unknown as AgentDefaultView;
    const host = mount(() => createComponent(AgentRow, {
      agent: lent, defaults: own, pluginName: "Wiki", workspace: "dev", workspaceName: "Dev", inheritedApproval: "never", generalEffort: null, sharedTier: true, onSaved: () => undefined,
    }));
    const row = host.querySelector("[data-agent]");
    const details = host.querySelector<HTMLButtonElement>('[data-action="agent-details"]');
    expect([host.querySelector("b")?.textContent, host.querySelector("[data-own-default]")?.textContent]).toEqual(["Page writer", "Own default"]);
    expect(host.textContent).toContain("wiki.page-writer");
    expect([details?.getAttribute("aria-expanded"), details?.getAttribute("aria-label"), row?.hasAttribute("data-open")]).toEqual(["false", "Details of Page writer", false]);
    // What a closed row hides is marked for the row's look: its file's values and its default's selects.
    expect(host.querySelector('select[data-default-field="effort"]')?.closest(".ag-fold")).not.toBeNull();
    // The tier mark is beside the name, outside what a closed row hides.
    const mark = host.querySelector('[data-agent-tier="shared"]');
    expect([mark?.textContent, mark?.getAttribute("title")]).toEqual(["Tier not mapped", "no tier mapped on Demo: the file's model is skipped"]);
    expect([mark?.closest(".ag-fold") ?? null, mark?.parentElement?.contains(details ?? null)]).toEqual([null, true]);
    details?.click();
    expect([details?.getAttribute("aria-expanded"), row?.hasAttribute("data-open")]).toEqual(["true", true]);
    expect(host.querySelector('[data-file="effort"]')?.textContent).toBe("EffortMedium");
  });
});
