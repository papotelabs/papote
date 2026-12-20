// @vitest-environment jsdom
// `ui-agent-chip` drawn (ui/plugins/RemoteAgentChip.tsx; wiki: Automated notes › The panel): the
// shell's own chip under the field's label, its panel with Agent, Provider, Model and Effort but no
// Approval entry and no cache note; a choice shown at once and sent as `change { value }`; a value
// that does not read refused with `bad-prop`.

import type { AgentDefaultView } from "@bindings/AgentDefaultView";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ModelOption } from "@bindings/ModelOption";
import type { TiersView } from "@bindings/TiersView";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { FakeWorker } from "./fakes";

const worker = new FakeWorker();

type Handler = (params: Record<string, unknown>) => unknown;
const handlers = vi.hoisted(() => new Map<string, Handler>());
const request = vi.hoisted(() => vi.fn((method: string, params: Record<string, unknown>) => {
  const h = handlers.get(method);
  return h ? Promise.resolve().then(() => h(params)) : Promise.reject(new Error(`no ${method}`));
}));
const startConversation = vi.hoisted(() => vi.fn<(workspace: string | null, text: string) => Promise<string>>(() => Promise.resolve("c_new")));
/** The workspace topic as the test sets it (its `agentDefaults` change in another window). */
const workspaceTopic = vi.hoisted((): { set: (state: unknown) => unknown; get: () => unknown } => ({ set: (state) => state, get: () => ({ status: "loading" }) }));
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, { request });
  const { createSignal } = await import("solid-js");
  const [get, set] = createSignal<unknown>({ status: "loading" });
  Object.assign(workspaceTopic, { get, set });
  return { ...real, useWorkspace: () => () => workspaceTopic.get(), startConversation };
});
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined, framedWorkspace: () => "dev" }));

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  viewDeps: (): RuntimeDeps => ({
    load: () => Promise.resolve("// view"),
    spawn: () => worker,
    call: () => Promise.resolve(null),
    setTimer: () => 1,
    clearTimer: () => undefined,
    later: () => undefined,
  }),
  listenToViewEvents: () => () => undefined,
  reloadsOf: () => 0,
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: undefined }),
  forgetViews: () => undefined,
}));

const { RemoteView } = await import("../src/ui/plugins/RemoteView");
const { setChoices } = await import("../src/state/choices");
const { tiersChanged } = await import("../src/state/tiers");

const model = (id: string, label: string): ModelOption => ({ id, label, takesEffort: true, takesImages: true, defaultEffort: null });
const AGENTS = [{ name: "assistant", label: "Assistant" }, { name: "wiki.writer", label: "Wiki writer" }];
const OPTIONS: ChoiceOptions = {
  agents: AGENTS,
  providers: [
    { id: "anthropic", label: "Anthropic", kind: "api", reason: null, defaultModel: "sonnet", models: [model("sonnet", "Sonnet 5.5"), model("haiku", "Haiku 4.5"), model("balanced", "Balanced")] },
    { id: "ollama", label: "Ollama", kind: "api", reason: null, defaultModel: "qwen", models: [model("qwen", "Qwen"), model("llama", "Llama")] },
  ],
};
const row = (name: string, id: string, effort: AgentDefaultView["resolved"]["effort"]): AgentDefaultView => ({
  name, label: name, default: null, resolved: { provider: "anthropic", model: id, effort }, defaultUnavailable: false,
});

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  handlers.clear();
  request.mockClear();
  workspaceTopic.set({ status: "loading" });
});

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

function q(host: ParentNode, sel: string): HTMLElement {
  const el = host.querySelector(sel);
  if (!(el instanceof HTMLElement)) throw new Error(`missing ${sel}`);
  return el;
}

/** The `change` events the shell posted the view, oldest first. */
const changes = () => worker.posted.flatMap((m) => {
  const e = m as { t?: string; node?: string; name?: string; payload?: unknown };
  return e.t === "event" && e.name === "change" ? [{ node: e.node, payload: e.payload }] : [];
});

const ROWS = [row("assistant", "haiku", "high"), row("wiki.writer", "sonnet", null)];

/** A view in workspace `dev` holding one `ui-agent-chip` with `value`, listening to `change`. */
async function mount(value: unknown, agents: AgentDefaultView[] = ROWS): Promise<HTMLElement> {
  setChoices({ status: "ready", error: null, options: OPTIONS });
  handlers.set("settings.agents", () => ({ agents }));
  handlers.set("conversation.choices", () => ({ ...OPTIONS, agents: AGENTS }));
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "dev", plugin: "dashboard", pluginName: "Dashboard", path: "views/tab.js", viewId: "tab", slot: "shell.tab", context: {},
  }), host);
  await flush();
  worker.emit({ t: "mutations", records: [
    { op: "insert", parent: "~", index: 0, node: { id: "chip", kind: "element", tag: "ui-agent-chip", props: { label: "Agent", value }, events: ["change"], children: [] } },
  ] });
  await flush();
  worker.posted = [];
  return host;
}

/** Opens the chip's panel and answers it (the popover is drawn in the window's layer, not in the view). */
async function openPanel(host: HTMLElement): Promise<HTMLElement> {
  q(host, '[data-action="agent-chip"]').click();
  await flush();
  return q(document, '[data-overlay="popover"]');
}

describe("ui-agent-chip", () => {
  it("draws the shell's chip under the field's label, the absent options as the agent's default", async () => {
    const host = await mount({ agent: "assistant" });
    const field = q(host, ".ui-agent-chip");
    expect(field.getAttribute("role")).toBe("group");
    expect(document.getElementById(field.getAttribute("aria-labelledby") ?? "")?.textContent).toBe("Agent");
    expect(q(field, '[data-chip="agent"]').textContent).toBe("Assistant");
    expect(q(field, '[data-chip="model"]').textContent).toBe("Haiku 4.5");
    expect(q(field, '[data-chip="effort"]').textContent).toBe("high");
    expect(request).toHaveBeenCalledWith("settings.agents", { workspace: "dev" });
    expect(request).toHaveBeenCalledWith("conversation.choices", { workspace: "dev" });
  });

  it("has Agent, Provider, Model and Effort in its panel, and no Approval entry, Tools entry or cache note", async () => {
    // An approval level a view sends is not read: the chip and its panel never show one.
    const host = await mount({ agent: "assistant", approvalMode: "never" });
    expect(host.querySelector('[data-chip="approval"]')).toBeNull();
    const panel = await openPanel(host);
    for (const section of ["agent", "provider", "model", "effort"]) expect(panel.querySelector(`[data-pp="${section}"]`)).not.toBeNull();
    expect(panel.querySelector('[data-pp="approval"]')).toBeNull();
    expect(panel.querySelector('[data-pp-choices="approval"]')).toBeNull();
    expect(panel.querySelector('[data-pp="cache-note"]')).toBeNull();
    expect(panel.textContent).not.toContain("Approval");
    expect(panel.textContent).not.toContain("Tools");
    expect([...panel.querySelectorAll('[data-pp-choices="agent"] [role="option"]')].map((o) => o.getAttribute("data-value"))).toEqual(["assistant", "wiki.writer"]);
    expect([...panel.querySelectorAll('[data-pp-choices="model"] [role="option"]')].map((o) => o.getAttribute("data-value"))).toEqual(["sonnet", "haiku", "balanced"]);
  });

  it("shows a choice at once and sends change with the whole value, the untouched options left out", async () => {
    const host = await mount({ agent: "assistant" });
    const panel = await openPanel(host);
    q(panel, '[data-pp-choices="model"] [data-value="balanced"]').click();
    await flush();
    expect(changes()).toEqual([{ node: "chip", payload: { value: { agent: "assistant", provider: "anthropic", model: "balanced" } } }]);
    expect(q(host, '[data-chip="model"]').textContent).toBe("Balanced");
    q(panel, '[data-pp-choices="effort"] [data-value="low"]').click();
    await flush();
    expect(changes().at(-1)).toEqual({ node: "chip", payload: { value: { agent: "assistant", provider: "anthropic", model: "balanced", effort: "low" } } });
    expect(q(host, '[data-chip="effort"]').textContent).toBe("low");
    q(panel, '[data-pp-choices="agent"] [data-value="wiki.writer"]').click();
    await flush();
    expect(changes().at(-1)).toEqual({ node: "chip", payload: { value: { agent: "wiki.writer", provider: "anthropic", model: "balanced", effort: "low" } } });
    expect(q(host, '[data-chip="agent"]').textContent).toBe("Wiki writer");
    q(panel, '[data-pp-choices="provider"] [data-value="ollama"]').click();
    await flush();
    expect(changes().at(-1)).toEqual({ node: "chip", payload: { value: { agent: "wiki.writer", provider: "ollama", model: "qwen", effort: "low" } } });
  });

  it("follows the value the view sets back", async () => {
    const host = await mount({ agent: "assistant" });
    worker.emit({ t: "mutations", records: [{ op: "prop", id: "chip", name: "value", value: { agent: "wiki.writer", provider: "ollama", model: "qwen", effort: "max" } }] });
    await flush();
    expect(q(host, '[data-chip="agent"]').textContent).toBe("Wiki writer");
    expect(q(host, '[data-chip="model"]').textContent).toBe("Qwen");
    expect(q(host, '[data-chip="effort"]').textContent).toBe("max");
  });

  it("shows an agent's new default once the workspace's defaults change, with no wait drawn between", async () => {
    const host = await mount({ agent: "assistant" });
    expect(q(host, '[data-chip="model"]').textContent).toBe("Haiku 4.5");
    // Another window gives the Assistant Sonnet: the workspace topic says its defaults changed.
    handlers.set("settings.agents", () => ({ agents: [row("assistant", "sonnet", "high"), row("wiki.writer", "sonnet", null)] }));
    workspaceTopic.set({ status: "ready", error: null, errorCode: null, data: { agentDefaults: { assistant: { model: "sonnet" } } } });
    expect(q(host, '[data-chip="model"]').textContent).toBe("Haiku 4.5");
    await flush();
    expect(q(host, '[data-chip="model"]').textContent).toBe("Sonnet 5.5");
    expect(request.mock.calls.filter(([m]) => m === "settings.agents")).toHaveLength(2);
  });

  it("says why when the choices could not be listed, and lists them again on Try again", async () => {
    // No row for the agent: what it runs on is Papote's default, which the choices give.
    const host = await mount({ agent: "assistant" }, [row("wiki.writer", "sonnet", null)]);
    expect(q(host, '[data-chip="model"]').textContent).toBe("Sonnet 5.5");
    setChoices({ status: "error", error: "Not connected to Papote's backend", options: null });
    await flush();
    expect(host.querySelector('[data-chip="model"]')).toBeNull();
    expect(q(host, '[role="alert"]').textContent).toBe("The choices could not be listed: Not connected to Papote's backend.");
    // Investigate hands the error to an agent, with the plugin that drew the chip.
    startConversation.mockClear();
    q(host, '[data-action="investigate"]').click();
    await flush();
    const sent = startConversation.mock.calls[0]?.[1] ?? "";
    expect(sent).toContain("The choices could not be listed: Not connected to Papote's backend.");
    expect(sent).toContain("- Page or section: Agent chip in a plugin view");
    handlers.set("conversation.choices", () => OPTIONS);
    q(host, '[data-action="agent-chip-retry"]').click();
    await flush();
    expect(request).toHaveBeenCalledWith("conversation.choices", {});
    expect(q(host, '[data-chip="model"]').textContent).toBe("Sonnet 5.5");
  });

  it("says when the agent's default could not be read, rather than show another model, and reads it again on Try again", async () => {
    setChoices({ status: "ready", error: null, options: OPTIONS });
    handlers.set("settings.agents", () => { throw new Error("the workspace cannot be read"); });
    handlers.set("conversation.choices", () => ({ ...OPTIONS, agents: AGENTS }));
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(RemoteView, {
      workspace: "dev", plugin: "dashboard", pluginName: "Dashboard", path: "views/tab.js", viewId: "tab", slot: "shell.tab", context: {},
    }), host);
    await flush();
    worker.emit({ t: "mutations", records: [
      { op: "insert", parent: "~", index: 0, node: { id: "chip", kind: "element", tag: "ui-agent-chip", props: { label: "Agent", value: { agent: "assistant" } }, events: ["change"], children: [] } },
    ] });
    await flush();
    expect(host.querySelector('[data-chip="model"]')).toBeNull();
    expect(q(host, '[role="alert"]').textContent).toBe("What this agent runs on could not be read.");
    startConversation.mockClear();
    q(host, '[data-action="investigate"]').click();
    await flush();
    const sent = startConversation.mock.calls[0]?.[1] ?? "";
    expect(sent).toContain("What this agent runs on could not be read.\nthe workspace cannot be read");
    expect(sent).toContain("- Agent: assistant");
    expect(sent).toContain("- Read: agent defaults");
    handlers.set("settings.agents", () => ({ agents: ROWS }));
    q(host, '[data-action="agent-chip-again"]').click();
    await flush();
    expect(q(host, '[data-chip="model"]').textContent).toBe("Haiku 4.5");
  });

  it("refuses in its panel a model whose name is longer than a chip keeps, and sends nothing", async () => {
    const long = "m".repeat(201);
    const [anthropic, ollama] = OPTIONS.providers;
    if (!anthropic || !ollama) throw new Error("two providers");
    const options: ChoiceOptions = { ...OPTIONS, providers: [{ ...anthropic, models: [...anthropic.models, model(long, "Long")] }, ollama] };
    const host = await mount({ agent: "assistant" });
    setChoices({ status: "ready", error: null, options });
    await flush();
    const panel = await openPanel(host);
    q(panel, `[data-pp-choices="model"] [data-value="${long}"]`).click();
    await flush();
    expect(changes()).toEqual([]);
    expect(panel.textContent).toContain("too long to keep here");
  });

  it("shows the model a tier named as the value's model maps to on its provider", async () => {
    handlers.set("providers.tiers", (): TiersView => ({
      providers: [{ provider: "ollama", label: "Ollama", noneMapped: false, tiers: [{ tier: "balanced", model: "llama", saved: "llama", suggested: null, standsIn: null }] }],
    }));
    const host = await mount({ agent: "assistant", provider: "ollama", model: "balanced" });
    expect(q(host, '[data-chip="model"]').textContent).toBe("Llama");
    expect(changes()).toEqual([]);
  });

  it("hides the model of a tier remapped in Settings until the new mapping is read", async () => {
    const tiers = (fast: string): TiersView => ({
      providers: [{ provider: "ollama", label: "Ollama", noneMapped: false, tiers: [{ tier: "fast", model: fast, saved: fast, suggested: null, standsIn: null }] }],
    });
    handlers.set("providers.tiers", () => tiers("qwen"));
    // The Assistant's file asks for `fast`; the view names Ollama alone: the chip shows fast there.
    const asking = { ...row("assistant", "haiku", "high"), tier: { asked: "fast", provider: "anthropic", used: "fast" } } satisfies AgentDefaultView;
    const host = await mount({ agent: "assistant", provider: "ollama" }, [asking]);
    expect(q(host, '[data-chip="model"]').textContent).toBe("Qwen");
    // Fast now runs Llama there: the old model is not shown while the new mapping is read.
    let answer: (view: TiersView) => void = () => undefined;
    handlers.set("providers.tiers", () => new Promise<TiersView>((r) => { answer = r; }));
    tiersChanged();
    await flush();
    expect(host.querySelector('[data-chip="model"]')).toBeNull();
    expect(host.textContent).toContain("Reading the agent's default…");
    answer(tiers("llama"));
    await flush();
    expect(q(host, '[data-chip="model"]').textContent).toBe("Llama");
  });

  it("refuses a value that does not read, shows the Assistant, and still sends a clean value on a choice", async () => {
    for (const bad of [{ agent: "" }, { agent: "assistant", effort: "extreme" }, { agent: "assistant", provider: 7 }, "assistant", null]) {
      dispose?.();
      document.body.innerHTML = "";
      const host = await mount({ agent: "assistant" });
      worker.emit({ t: "mutations", records: [{ op: "prop", id: "chip", name: "value", value: bad }] });
      await flush();
      expect(worker.posted).toContainEqual(expect.objectContaining({ t: "error", code: "bad-prop", node: "chip" }));
      expect(q(host, '[data-chip="agent"]').textContent).toBe("Assistant");
      expect(q(host, '[data-chip="model"]').textContent).toBe("Haiku 4.5");
    }
    const host = await mount({ agent: 3, model: { toString: "x" } });
    const panel = await openPanel(host);
    q(panel, '[data-pp-choices="model"] [data-value="sonnet"]').click();
    await flush();
    expect(changes()).toEqual([{ node: "chip", payload: { value: { agent: "assistant", provider: "anthropic", model: "sonnet" } } }]);
  });
});
