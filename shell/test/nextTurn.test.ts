// @vitest-environment jsdom
// The hot switch of the agent chip and the approval levels' words: `chooseFor` answers the fields
// a running turn keeps (`nextTurn`), the chip gathers them while the turn runs and its panel names
// them, never once the turn ended or when none waits; the level's line says it applies at once; the
// built-in levels' lines follow the core's; Never ask's empty locked rows say they do not apply.

import type { Conversation } from "@bindings/Conversation";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ModelOption } from "@bindings/ModelOption";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { LevelRule } from "../src/api/levelWire";
import { conversation } from "./runningFixtures";

type Handler = (params: Record<string, unknown>) => unknown;
const handlers = vi.hoisted(() => new Map<string, Handler>());
const request = vi.hoisted(() => vi.fn((method: string, params: Record<string, unknown>) => {
  const h = handlers.get(method);
  return h ? Promise.resolve().then(() => h(params)) : new Promise(() => undefined);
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

import { chooseFor, setChoices } from "../src/state/choices";
import { itemWords } from "../src/state/levelRules";
import { matchedName } from "../src/ui/settings/levelRowNames";
import { mergeNextTurn, nextTurnNote, nextTurnOf, turnRunning } from "../src/state/nextTurn";
import { approvalWords } from "../src/state/pame";
import { AgentChip } from "../src/ui/dock/AgentChip";
import { AgentPanel } from "../src/ui/dock/AgentPanel";
import { LockedRows } from "../src/ui/settings/LockedRows";

const model = (id: string): ModelOption => ({ id, label: id, takesEffort: true, takesImages: true, defaultEffort: null });
const OPTIONS: ChoiceOptions = {
  agents: [{ name: "assistant", label: "Assistant" }],
  providers: [
    { id: "anthropic", label: "Anthropic", kind: "api", reason: null, defaultModel: "m", models: [model("m"), model("n")] },
    { id: "ollama", label: "Ollama", kind: "api", reason: null, defaultModel: "q", models: [model("q")] },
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
  handlers.clear();
  request.mockClear();
});

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

function mount(view: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(view as () => Element, host);
  return host;
}

function q(host: ParentNode, sel: string): HTMLElement {
  const el = host.querySelector(sel);
  if (!(el instanceof HTMLElement)) throw new Error(`missing ${sel}`);
  return el;
}

describe("what a running turn keeps", () => {
  it("reads a turn as running while it works or waits on a card", () => {
    expect(turnRunning("working")).toBe(true);
    expect(turnRunning("needs-you")).toBe(true);
    expect(turnRunning("your-turn")).toBe(false);
    expect(turnRunning("done")).toBe(false);
    // Cut off by a restart: no turn holds the old choice, so a change is taken at once.
    expect(turnRunning("interrupted")).toBe(false);
  });

  it("reads the fields from an answer, and none from a place that answers nothing", () => {
    expect(nextTurnOf(["provider", "model", "approvalMode", 3])).toEqual(["provider", "model"]);
    expect(nextTurnOf(undefined)).toEqual([]);
    expect(nextTurnOf({ nextTurn: ["agent"] })).toEqual([]);
  });

  it("gathers the fields once each, in the panel's order", () => {
    expect(mergeNextTurn(["effort"], ["model", "agent", "effort"])).toEqual(["agent", "model", "effort"]);
    expect(mergeNextTurn([], [])).toEqual([]);
  });

  it("names them in a note, and says nothing when none waits", () => {
    expect(nextTurnNote([])).toBeNull();
    expect(nextTurnNote(["model"])).toBe("The running turn keeps its model: this change applies from the next turn.");
    expect(nextTurnNote(["effort", "provider", "model"])).toBe("The running turn keeps its provider, model, and effort: this change applies from the next turn.");
  });

  it("chooseFor sends the change and answers the server's nextTurn", async () => {
    handlers.set("conversation.choose", () => ({ conversation: conversation("c1", "dev", "working"), effortIgnored: false, nextTurn: ["provider", "model"] }));
    await expect(chooseFor("c1", { provider: "ollama" })).resolves.toEqual(["provider", "model"]);
    expect(request).toHaveBeenCalledWith("conversation.choose", { conversation: "c1", choice: { provider: "ollama" } });
  });
});

describe("the agent panel's notes", () => {
  const panel = (nextTurn: readonly ("model" | "provider")[] | undefined) => mount(() => createComponent(AgentPanel, {
    id: "p", value: { agent: "assistant", provider: "anthropic", model: "m", effort: null, approvalMode: "never" }, workspace: "dev", hasMessages: true,
    nextTurn, onChoose: () => Promise.resolve(), onLeave: () => undefined,
  }));

  it("shows the next-turn note only when a field waits", () => {
    setChoices({ status: "ready", error: null, options: OPTIONS });
    expect(q(panel(["model"]), '[data-pp="next-turn"]').textContent).toContain("keeps its model");
    dispose?.();
    expect(panel([]).querySelector('[data-pp="next-turn"]')).toBeNull();
    dispose?.();
    expect(panel(undefined).querySelector('[data-pp="next-turn"]')).toBeNull();
  });

  it("says the level applies at once, and the cache note covers a running turn", () => {
    setChoices({ status: "ready", error: null, options: OPTIONS });
    const host = panel(undefined);
    expect(q(host, '[data-pp="approval-line"]').textContent).toBe("Never asks: only a deny refuses. Applies at once, from the agent's next action.");
    expect(q(host, '[data-pp="cache-note"]').textContent).toContain("next model call, in the running turn or the next");
  });
});

describe("the agent chip on an open conversation", () => {
  it("gathers what the running turn keeps, and forgets it once the turn ends", async () => {
    setChoices({ status: "ready", error: null, options: OPTIONS });
    handlers.set("conversation.choices", () => OPTIONS);
    const [conv, setConv] = createSignal<Conversation>(conversation("c1", "dev", "working"));
    let answer: unknown = ["provider", "model"];
    const host = mount(() => createComponent(AgentChip, {
      get value() { return conv(); }, workspace: "dev", panelId: "pame-c1", get conversation() { return conv(); },
      onChoose: () => Promise.resolve(answer),
    }));
    q(host, '[data-action="agent-chip"]').click();
    await flush();
    const popover = q(document, '[data-overlay="popover"]');
    q(popover, '[data-pp-choices="provider"] [data-value="ollama"]').click();
    await flush();
    expect(q(popover, '[data-pp="next-turn"]').textContent).toContain("keeps its provider and model");
    answer = ["effort"];
    q(popover, '[data-pp-choices="effort"] [data-value="low"]').click();
    await flush();
    expect(q(popover, '[data-pp="next-turn"]').textContent).toContain("keeps its provider, model, and effort");
    setConv({ ...conv(), state: "your-turn" });
    await flush();
    expect(popover.querySelector('[data-pp="next-turn"]')).toBeNull();
    // A change answered once no turn runs leaves nothing waiting.
    q(popover, '[data-pp-choices="effort"] [data-value="high"]').click();
    await flush();
    expect(popover.querySelector('[data-pp="next-turn"]')).toBeNull();
  });
});

describe("the approval levels' words", () => {
  it("follows the core's lines for Only most important and Never ask", () => {
    expect(approvalWords("important-only").line).toBe("Never asks, except before giving a plugin a large permission or letting a command reach a host.");
    expect(approvalWords("never").line).toBe("Never asks: only a deny refuses.");
  });

  it("names the third locked row and what tool.add items do", () => {
    const locked: LevelRule[] = [{ item: "plugin.grant:*", state: "ask", size: "large" }, { item: "workspace.delete:*", state: "ask" }, { item: "tool.add:*", state: "ask", size: "large" }];
    expect(matchedName({ row: "locked", index: 0 }, { locked })).toBe("the locked row “Adds any permission to any plugin”");
    expect(matchedName({ row: "locked", index: 2 }, { locked })).toBe("the locked row “Adds any tool to a conversation”");
    expect(matchedName({ row: "locked", index: 9 }, { locked })).toBe("a locked row");
    expect(itemWords("tool.add:*")).toBe("Adds any tool to a conversation");
    expect(itemWords("tool.add:git.*")).toBe("Adds any tool of git to a conversation");
    expect(itemWords("tool.add:git.p*")).toBe("Adds any tool matching git.p* to a conversation");
    expect(itemWords("tool.add:git.push")).toBe("Adds the tool git.push to a conversation");
  });
});

describe("the locked rows", () => {
  const draw = (rows: readonly LevelRule[] | null) => mount(() => createComponent(LockedRows, { rows, hit: null }));

  it("says a level that never asks has none, rather than that they are loading", () => {
    const host = draw([]);
    expect(q(host, '[data-locked-rows="never-asks"]').textContent).toContain("This level never asks");
    expect(host.querySelector('[data-row="locked"]')).toBeNull();
    expect(host.textContent).not.toContain("show once a level is read");
  });

  it("says they show once read, and lists them with their words", () => {
    expect(draw(null).textContent).toContain("The locked rows show once a level is read.");
    dispose?.();
    const host = draw([{ item: "tool.add:*", size: "large", state: "ask" }, { item: "workspace.delete:*", state: "ask" }]);
    const rows = [...host.querySelectorAll('[data-row="locked"]')].map((r) => r.textContent);
    // The plain words lead, the item as written follows, and Locked and Ask are one mark.
    expect(rows[0]).toBe("Adds any tool to a conversationtool.add:*When it is large: asks on every level that asks at all, whatever is below.Locked · Ask");
    expect(rows[1]).toContain("Deletes a workspaceworkspace.delete:*Asks on every level that asks at all");
    expect(host.querySelector('[data-locked-rows="never-asks"]')).toBeNull();
  });
});
