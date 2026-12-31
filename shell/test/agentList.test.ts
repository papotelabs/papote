// @vitest-environment jsdom
// The agent chip's panel, its pure part and its Agent column: wide or narrow by the room; the
// agents in Recently used and A to Z as a search leaves them (state/agentPanel.ts, ui/dock/AgentList.tsx);
// Recently used kept per workspace (state/recentAgents.ts); the Effort row's Auto; the Model
// column's rows; and the panel's place beside the chip (Popover's `fit`, placement.ts's placeBeside).

import type { AgentOption } from "@bindings/AgentOption";
import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ProviderStatus } from "@bindings/ProviderStatus";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  AUTO, agentOfRow, agentRows, effortChoices, effortOfChoice, effortValue, modelRows, narrowWidthRem, panelLayout, unusableLines,
} from "../src/state/agentPanel";
import {
  RECENT_KEPT, forgetRecentAgents, pruneRecentAgents, readRecentAgents, recentAgentsOf, recordRecentAgent, withRecentAgent,
} from "../src/state/recentAgents";
import { AgentList } from "../src/ui/dock/AgentList";
import { Popover } from "../src/ui/lib";

let dispose: (() => void) | undefined;
beforeEach(() => { localStorage.clear(); forgetRecentAgents(); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const agent = (name: string, label: string): AgentOption => ({ name, label });
const NINE = [
  agent("assistant", "Assistant"), agent("rust-writer", "Rust writer"), agent("resume", "Résumé maker"),
  ...["f", "e", "d", "c", "b", "a"].map((x) => agent(`helper-${x}`, `Helper ${x.toUpperCase()}`)),
];

describe("wide or narrow", () => {
  it("opens wide wherever the window holds the three columns, else narrow", () => {
    expect(panelLayout({ width: 1280, height: 800 })).toBe("wide");
    expect(panelLayout({ width: 776, height: 360 })).toBe("wide");
    // A window too narrow or too short takes the steps.
    expect(panelLayout({ width: 775, height: 800 })).toBe("narrow");
    expect(panelLayout({ width: 700, height: 800 })).toBe("narrow");
    expect(panelLayout({ width: 1280, height: 340 })).toBe("narrow");
  });

  it("gives the narrow panel 360 px at most, the window's width less the edges, never under 288 px", () => {
    expect(narrowWidthRem(700)).toBe(22.5);
    expect(narrowWidthRem(336)).toBe(20);
    expect(narrowWidthRem(300)).toBe(18);
  });
});

describe("the agents' rows", () => {
  it("lists all A to Z, with no Recently used while none was chosen or the list is short", () => {
    const { rows, selected } = agentRows(NINE, [], "", "assistant");
    expect(rows.map((r) => r.agent.label).slice(0, 4)).toEqual(["Assistant", "Helper A", "Helper B", "Helper C"]);
    expect(rows.every((r) => r.group === "all")).toBe(true);
    expect(selected).toBe("assistant");
    expect(agentRows(NINE.slice(0, 3), ["resume"], "", "assistant").rows.some((r) => r.group === "recent")).toBe(false);
  });

  it("puts up to three Recently used first, those still offered, the chosen one checked there", () => {
    const { rows, selected } = agentRows(NINE, ["gone", "rust-writer", "assistant", "helper-a", "helper-b"], "", "assistant");
    const recent = rows.filter((r) => r.group === "recent");
    expect(recent.map((r) => r.value)).toEqual(["recent:rust-writer", "recent:assistant", "recent:helper-a"]);
    expect(selected).toBe("recent:assistant");
    expect(agentOfRow(selected)).toBe("assistant");
    expect(agentOfRow("assistant")).toBe("assistant");
  });

  it("drops Recently used while searching, keeps the chosen agent, and says when nothing matches", () => {
    const found = agentRows(NINE, ["rust-writer"], "RESUME", "assistant");
    expect(found.rows.map((r) => r.value)).toEqual(["assistant", "resume"]);
    expect(found.none).toBe(false);
    const none = agentRows(NINE, ["rust-writer"], "nobody", "assistant");
    expect([none.rows.map((r) => r.value), none.none]).toEqual([["assistant"], true]);
  });
});

describe("Recently used, per workspace", () => {
  it("reads only names, once each, at most the kept number", () => {
    expect(readRecentAgents("x")).toEqual([]);
    expect(readRecentAgents(["a", 3, "", "a", "b"])).toEqual(["a", "b"]);
    expect(readRecentAgents(Array.from({ length: 20 }, (_, i) => `a${String(i)}`))).toHaveLength(RECENT_KEPT);
    expect(withRecentAgent(["a", "b", "c"], "b")).toEqual(["b", "a", "c"]);
  });

  it("keeps each workspace's own list, none outside a workspace, and forgets agents no longer offered", () => {
    recordRecentAgent("dev", "rust-writer");
    recordRecentAgent("dev", "assistant");
    recordRecentAgent("ops", "helper-a");
    recordRecentAgent(null, "assistant");
    expect(recentAgentsOf("dev")).toEqual(["assistant", "rust-writer"]);
    expect(recentAgentsOf("ops")).toEqual(["helper-a"]);
    expect(recentAgentsOf(null)).toEqual([]);
    // Kept on this machine: read again from the storage.
    forgetRecentAgents();
    expect(recentAgentsOf("dev")).toEqual(["assistant", "rust-writer"]);
    pruneRecentAgents("dev", ["assistant"]);
    expect(recentAgentsOf("dev")).toEqual(["assistant"]);
    pruneRecentAgents("dev", []);
    expect(recentAgentsOf("dev")).toEqual([]);
    expect([...Array(localStorage.length).keys()].map((i) => localStorage.key(i))).toEqual(["papote.recent-agents.ops"]);
    pruneRecentAgents(null, []);
  });
});

describe("the Effort row and the Model column", () => {
  const model = (id: string, takesEffort = true) => ({ id, label: id.toUpperCase(), takesEffort, takesImages: true, defaultEffort: takesEffort ? ("high" as const) : null });
  const OPTIONS: ChoiceOptions = {
    agents: [],
    providers: [{ id: "p", label: "P", kind: "api", reason: null, defaultModel: "a", models: [model("a"), model("b", false), ...["c", "d", "e", "f", "g", "h", "i"].map((x) => model(x))] }],
  };

  it("offers Auto first, named by the model's own level, which clears the effort", () => {
    const value = { agent: "x", provider: "p", model: "a", effort: null };
    expect(effortChoices(OPTIONS, value).map((c) => c.label)).toEqual(["Auto (High)", "Low", "Medium", "High", "Max"]);
    expect(effortChoices(OPTIONS, { ...value, model: "b" })[0]?.label).toBe("Auto");
    expect([effortValue(null), effortValue("low")]).toEqual([AUTO, "low"]);
    expect([effortOfChoice(AUTO), effortOfChoice("max"), effortOfChoice("extreme")]).toEqual([null, "max", undefined]);
  });

  it("lists the provider's models, the one no longer offered first and greyed, a search keeping the current one", () => {
    const value = { agent: "x", provider: "p", model: "a", effort: null };
    expect(modelRows(OPTIONS, value, "")).toHaveLength(9);
    expect(modelRows(OPTIONS, value, "")[1]).toEqual({ value: "b", label: "B", detail: "no effort setting" });
    expect(modelRows(OPTIONS, value, "h").map((r) => r.value)).toEqual(["a", "h"]);
    const gone = modelRows(OPTIONS, { ...value, model: "old" }, "");
    expect(gone[0]).toEqual({ value: "old", label: "old", detail: "not offered", disabled: true });
  });

  it("words each provider not set up with why", () => {
    const row: ProviderStatus = { id: "mammouth", label: "Mammouth", kind: "api", state: "not-configured", detail: "", models: [], detectedModels: [], isDefault: false, defaultReason: null, problem: "no-key" };
    expect(unusableLines([row])).toEqual([{ id: "mammouth", text: "Mammouth: not set up, no API key." }]);
  });
});

describe("the Agent column", () => {
  const mount = (recent: string[] = []) => {
    for (const name of [...recent].reverse()) recordRecentAgent("dev", name);
    const host = document.createElement("div");
    document.body.append(host);
    const onChange = vi.fn<(agent: string) => void>();
    dispose = render(() => createComponent(AgentList, {
      layout: "wide", id: "x", value: "assistant", workspace: "dev", agents: NINE, outside: false, disabled: false, onChange,
    }), host);
    return { host, onChange };
  };

  it("searches label and name whatever the case and accents, keeps the chosen agent, says none, and empties on Escape", () => {
    const { host } = mount();
    const field = host.querySelector<HTMLInputElement>("[data-pp-filter]");
    if (!field) throw new Error("no search");
    const listed = () => Array.from(host.querySelectorAll("[role=option]"), (o) => o.getAttribute("data-value"));
    const type = (text: string) => { field.value = text; field.dispatchEvent(new InputEvent("input", { bubbles: true })); };
    type("RESUME");
    expect(listed()).toEqual(["assistant", "resume"]);
    type("st-wr");
    expect(listed()).toEqual(["assistant", "rust-writer"]);
    type("nobody");
    expect(listed()).toEqual(["assistant"]);
    expect(host.querySelector("[data-pp=no-agent]")?.textContent).toBe("No agent matches");
    // Filled, the field owns Escape (overlay.ts): it empties; empty, the panel's Escape goes back or closes.
    const escape = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    field.dispatchEvent(escape);
    expect([escape.defaultPrevented, field.value, field.getAttribute("data-own-escape")]).toEqual([true, "", "false"]);
    expect(listed()).toHaveLength(9);
  });

  it("draws Recently used under its heading, and a pick there names the agent", () => {
    const { host, onChange } = mount(["rust-writer", "assistant"]);
    const headings = [...host.querySelectorAll(".ui-listbox-heading")].map((h) => h.textContent);
    expect(headings).toEqual(["Recently used", "All agents · A to Z"]);
    expect(host.querySelector('[aria-selected="true"]')?.getAttribute("data-value")).toBe("recent:assistant");
    host.querySelector<HTMLElement>('[data-value="recent:rust-writer"]')?.click();
    expect(onChange).toHaveBeenCalledWith("rust-writer");
  });
});

describe("the panel beside its chip", () => {
  it("is capped to the room under the chip and the top bar", async () => {
    vi.stubGlobal("innerHeight", 600);
    vi.stubGlobal("ResizeObserver", class { observe(): void { /* measured once */ } disconnect(): void { /* nothing held */ } });
    Object.defineProperty(HTMLElement.prototype, "scrollHeight", { configurable: true, get: () => 900 });
    const chip = document.createElement("button");
    chip.getBoundingClientRect = () => DOMRect.fromRect({ x: 20, y: 60, width: 100, height: 20 });
    document.body.append(chip);
    const [open, setOpen] = createSignal(true);
    dispose = render(() => createComponent(Popover, { get open() { return open(); }, anchor: chip, label: "Agent", fit: true, onClose: () => { setOpen(false); }, children: "Body" }), document.body);
    const panel = () => document.querySelector<HTMLElement>("[data-overlay=popover]");
    // Under the chip: 600 less the edge, less the chip's bottom and the gap.
    await vi.waitFor(() => { expect(panel()?.style.maxHeight).toBe("508px"); });
    expect(panel()?.style.top).toBe("84px");
    vi.unstubAllGlobals();
  });
});
