// @vitest-environment jsdom
// Settings pages opened on a workspace (`?ws`), drawn, when the workspace changes: Agents drops the
// last workspace's general default before the new one answers (no select shows it, no change is
// built on it), and an agent's unset approval says it follows the workspace's default; Prepared
// conversations drops the last workspace's options, and leaves an editor whose preset went away
// for the list, saying so, rather than "Loading…" for ever.

import type { GeneralAgentDefaultView } from "@bindings/GeneralAgentDefaultView";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { PresetList } from "../src/state/preparedPresets";

const fake = vi.hoisted(() => ({
  general: new Map<string, () => Promise<unknown>>(),
  choices: new Map<string, () => Promise<unknown>>(),
  agents: [] as { name: string }[],
  rows: [] as unknown[],
}));
const request = vi.hoisted(() => vi.fn((method: string, params: { workspace?: string }) => {
  if (method === "conversation.choices") return fake.choices.get(params.workspace ?? "")?.() ?? new Promise(() => undefined);
  return Promise.reject(new Error(`no ${method}`));
}));
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, { request });
  return real;
});
vi.mock("../src/state/choices", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  listAgentDefaults: () => Promise.resolve(fake.rows),
  getGeneralAgentDefault: (slug: string) => fake.general.get(slug)?.() ?? new Promise(() => undefined),
}));
vi.mock("../src/state/agentList", () => ({ useAgents: () => () => ({ status: "ready", data: { agents: fake.agents }, error: null }) }));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "loading", data: undefined, error: null }),
}));
/** Sets the preset list the page reads; filled in by the mock below. */
const presetList = vi.hoisted((): { set: (list: PresetList | undefined) => void } => ({ set: () => undefined }));
vi.mock("../src/state/preparedPresets", async (importOriginal) => {
  const { createSignal: signal } = await import("solid-js");
  const [list, setList] = signal<PresetList | undefined>(undefined);
  presetList.set = (l) => { setList(() => l); };
  return { ...(await importOriginal<object>()), usePresetList: () => list };
});
vi.mock("../src/ui/settings/ApprovalLevels", () => ({ ApprovalLevels: () => null }));
vi.mock("../src/ui/settings/RiskSizes", () => ({ RiskSizes: () => null }));
vi.mock("../src/ui/settings/WorkspaceScope", () => ({ WorkspaceScope: () => null }));
vi.mock("../src/ui/settings/PreparedEditor", () => ({
  PreparedEditor: () => {
    const editor = document.createElement("div");
    editor.dataset.fake = "editor";
    return editor;
  },
}));
// A row that shows the options it was given, and opens the editor.
vi.mock("../src/ui/settings/PreparedRow", async () => {
  const { createRenderEffect } = await import("solid-js");
  return {
    GoneRow: () => null,
    PresetRow: (props: { preset: PreparedPreset; options: { tag?: string } | null; onEdit: () => void }) => {
      const row = document.createElement("button");
      row.dataset.fake = "row";
      row.dataset.id = props.preset.id;
      row.addEventListener("click", () => { props.onEdit(); });
      createRenderEffect(() => { row.dataset.options = props.options?.tag ?? "none"; });
      return row;
    },
  };
});

import { AgentDefaults } from "../src/ui/settings/AgentDefaults";
import { setChoices } from "../src/state/choices";
import { Agents } from "../src/ui/settings/Agents";
import { PreparedConversations } from "../src/ui/settings/PreparedConversations";
import { categoryLabel, pageLabel } from "../src/ui/settings/settingsViewStrings";

const snapshotOf = (slug: string) => ({
  workspace: { slug, name: slug.toUpperCase() }, agentDefaults: [], generalAgentDefault: null,
}) as unknown as WorkspaceSnapshot;

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  fake.general.clear();
  fake.choices.clear();
  fake.agents = [];
  fake.rows = [];
  presetList.set(undefined);
});

async function settle(): Promise<void> {
  for (let i = 0; i < 10; i += 1) await Promise.resolve();
  await new Promise((r) => setTimeout(r, 0));
}

function mountOn(page: (props: { snapshot: WorkspaceSnapshot }) => unknown, first: string) {
  const [snapshot, setSnapshot] = createSignal(snapshotOf(first));
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(page as (p: { snapshot: WorkspaceSnapshot }) => Element, { get snapshot() { return snapshot(); } }), host);
  return { host, switchTo: (slug: string) => { setSnapshot(snapshotOf(slug)); } };
}

describe("Settings › Agents on another workspace", () => {
  it("drops the last workspace's general default before the new one answers", async () => {
    const view: GeneralAgentDefaultView = { provider: "claude-code", unavailable: false };
    fake.general.set("a", () => Promise.resolve(view));
    const { host, switchTo } = mountOn(Agents, "a");
    await settle();
    // Reset shows while a default is set: the last workspace's, here, until the new one answers.
    const reset = () => host.querySelector('[data-general-default] [data-action="reset-default"]');
    expect(reset()).not.toBeNull();
    switchTo("b");
    await settle();
    expect(reset()).toBeNull();
  });

  it("says a tier warning two agents share once above the list, with the way to Model tiers, and the last level by its name", async () => {
    const tier = { asked: "best", provider: "demo", used: null };
    fake.agents = ["git.engineer", "git.reviewer", "wiki.writer"].map((name) => ({ name, description: "", origin: { kind: "plugin", plugin: name.slice(0, name.indexOf(".")) }, disallowedTools: [], ignored: [], unmappedTools: [] }));
    fake.rows = fake.agents.map(({ name }, i) => ({ name, label: name, default: null, defaultUnavailable: false, resolved: { provider: "demo", model: "demo", effort: null }, tier: i < 2 ? tier : { ...tier, asked: "fast", used: "balanced" } }));
    const { host } = mountOn(Agents, "a");
    await settle();
    const map = `Map tiers in ${categoryLabel("agents")} › ${pageLabel("agents/model-tiers")}`;
    const shared = [...host.querySelectorAll("[data-shared-tier]")];
    expect(shared.map((p) => p.textContent)).toEqual([`2 agents: no tier mapped on Demo: the file's model is skipped. ${map}`]);
    expect(shared[0]?.querySelector("a")?.getAttribute("href")).toBe("/settings/agents/model-tiers?ws=a#tiers");
    // Their rows keep a mark; a warning one agent alone has is marked on its closed row too, and whole with the link once opened.
    expect(host.querySelectorAll('[data-agent-tier="shared"]')).toHaveLength(2);
    const own = host.querySelector('[data-agent="wiki.writer"] [data-agent-tier="mark"]');
    expect([own?.textContent, own?.getAttribute("title"), own?.closest(".ag-fold") ?? null]).toEqual(["Tier not mapped", "Fast isn't mapped on Demo: uses Balanced", null]);
    expect(host.querySelector('[data-agent="wiki.writer"] .ag-fold[data-agent-tier="stands-in"] a')?.textContent).toBe(map);
    expect(host.querySelector("[data-approval-order]")?.textContent).toContain("Which approval level applies:");
    expect(host.querySelector("[data-approval-order]")?.textContent).toContain("Only most important");
  });

  it("names the level an agent's unset approval follows: the general default's", () => {
    const host = document.createElement("div");
    document.body.append(host);
    const row = { name: "papote", label: "Papote", default: null, defaultUnavailable: false, resolved: { provider: "anthropic", model: "opus", effort: null } };
    dispose = render(() => createComponent(AgentDefaults, {
      row: row as never, workspace: "a", workspaceName: "A", inheritedApproval: "never", fallbackEffort: null, onSaved: () => undefined,
    }), host);
    const first = host.querySelector<HTMLSelectElement>('select[data-default-field="approval"]')?.options[0]?.textContent;
    expect(first).toBe("Not set (Never ask)");
  });

  it("names the level an agent's unset effort runs at: its file's, else the model's", () => {
    setChoices({
      status: "ready", error: null,
      options: {
        agents: [],
        providers: [{
          id: "anthropic", label: "Anthropic", kind: "api", reason: null, defaultModel: "opus",
          models: [{ id: "opus", label: "Opus", takesEffort: true, takesImages: true, defaultEffort: "high" }],
        }],
      },
    });
    const draw = (effort: "low" | null, fallbackEffort: "medium" | null) => {
      const host = document.createElement("div");
      document.body.append(host);
      const row = { name: "papote", label: "Papote", default: effort === null ? null : { effort }, defaultUnavailable: false, resolved: { provider: "anthropic", model: "opus", effort } };
      const stop = render(() => createComponent(AgentDefaults, {
        row: row as never, workspace: "a", workspaceName: "A", inheritedApproval: "never", fallbackEffort, onSaved: () => undefined,
      }), host);
      const text = host.querySelector<HTMLSelectElement>('select[data-default-field="effort"]')?.options[0]?.textContent;
      stop();
      host.remove();
      return text;
    };
    try {
      expect(draw(null, null)).toBe("Not set (High)");
      expect(draw("low", "medium")).toBe("Not set (Medium)");
      expect(draw("low", null)).toBe("Not set (High)");
    } finally {
      setChoices({ status: "loading", error: null, options: null });
    }
  });
});

const preset = (id: string): PreparedPreset => ({ id, plugin: "own", place: "conversation", places: ["conversation"], inputs: [], needs: [], title: id, hidden: false }) as unknown as PreparedPreset;

describe("Settings › Prepared conversations on another workspace", () => {
  it("drops the last workspace's options before the new ones answer", async () => {
    fake.choices.set("a", () => Promise.resolve({ tag: "a" }));
    presetList.set({ presets: [preset("p1")], gone: [], wandHidden: [], error: null });
    const { host, switchTo } = mountOn(PreparedConversations, "a");
    await settle();
    expect(host.querySelector('[data-fake="row"]')?.getAttribute("data-options")).toBe("a");
    switchTo("b");
    await settle();
    expect(host.querySelector('[data-fake="row"]')?.getAttribute("data-options")).toBe("none");
  });

  it("goes back to the list, saying so, when the preset being edited goes away", async () => {
    presetList.set({ presets: [preset("p1"), preset("p2")], gone: [], wandHidden: [], error: null });
    const { host } = mountOn(PreparedConversations, "a");
    await settle();
    host.querySelector<HTMLButtonElement>('[data-fake="row"][data-id="p1"]')?.click();
    expect(host.querySelector('[data-fake="editor"]')).not.toBeNull();
    presetList.set({ presets: [preset("p2")], gone: [], wandHidden: [], error: null });
    await settle();
    expect(host.querySelector('[data-fake="editor"]')).toBeNull();
    expect(host.querySelector('[data-part="preset-gone"]')?.textContent).toContain("is gone");
    expect(host.querySelector('[data-fake="row"][data-id="p2"]')).not.toBeNull();
  });
});
