// @vitest-environment jsdom
// The conversation list's split ＋ New button (ui/prepared/NewButton.tsx) and the menu its ▾ part
// opens (ui/plugins/ShellMenu.tsx at `new-menu`): no ▾ part without a preset there, outside a
// workspace or with the place's switch off; the list says each preset's setup and how it starts,
// then Configure…; a pick passes the place, the open tab's selection and the open file. And the
// wand (ui/plugins/WandButton.tsx): a single preset starts at once with the same.

import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { presetFixture, usesFixture, type PresetFixture } from "./preparedFixtures";

const h = vi.hoisted(() => ({
  presets: [] as unknown[],
  hidden: [] as string[],
  file: null as string | null,
  picks: [] as { place: Record<string, unknown>; id: string }[],
}));

vi.mock("../src/state/preparedPresets", () => ({
  usePresets: () => () => h.presets,
  wandHiddenAt: (_ws: string, place: string) => h.hidden.includes(place),
}));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "ready", data: { plugins: {} } satisfies PluginsSnapshot }),
  workFacts: () => ({ file: h.file }),
  menuBlocks: () => [],
}));
vi.mock("../src/state/preparedStart", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  runPreset: (place: Record<string, unknown>, item: { preset: { id: string } }) => { h.picks.push({ place, id: item.preset.id }); return Promise.resolve(); },
}));

const { NewButton } = await import("../src/ui/prepared/NewButton");
const { ShellMenuHost } = await import("../src/ui/plugins/ShellMenu");
const { WandButton } = await import("../src/ui/plugins/WandButton");
const { closeShellMenu, menuRequest } = await import("../src/state/shellMenu");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
beforeEach(() => {
  h.presets = [];
  h.hidden = [];
  h.file = null;
  h.picks = [];
});
afterEach(() => {
  closeShellMenu();
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  window.getSelection()?.removeAllRanges();
});

const onNewMenu = (id: string, over: Partial<PresetFixture> = {}) => presetFixture(id, { places: ["new-menu"], uses: usesFixture(), ...over });

function mount(workspace: string | null, onNew = vi.fn()) {
  const host = document.createElement("div");
  document.body.append(host);
  const [ws] = createSignal(workspace);
  dispose = render(() => [createComponent(NewButton, { get workspace() { return ws(); }, onNew }), createComponent(ShellMenuHost, {})], host);
  return { host, onNew, caret: () => host.querySelector<HTMLButtonElement>('[data-action="new-from-prepared"]') };
}

describe("the split ＋ New button", () => {
  it("has no ▾ part with no preset at the New menu, outside a workspace, or with the place switched off", () => {
    h.presets = [presetFixture("own.1", { places: ["start"] })];
    const { host, caret, onNew } = mount("dev");
    expect(caret()).toBeNull();
    host.querySelector<HTMLButtonElement>('[data-action="new-conversation"]')?.click();
    expect(onNew).toHaveBeenCalledTimes(1);
    dispose?.();
    h.presets = [onNewMenu("own.2")];
    expect(mount(null).caret()).toBeNull();
    dispose?.();
    h.hidden = ["new-menu"];
    expect(mount("dev").caret()).toBeNull();
  });

  it("opens the New menu's presets: setup and how each starts, then Configure…", () => {
    h.presets = [
      onNewMenu("own.1", { title: "Review ticket", choice: { agent: "claude" }, inputs: [{ name: "t", type: "text" }, { name: "u", type: "bool" }] }),
      onNewMenu("own.2", { title: "Standup", choice: { provider: "gemini" } }),
      onNewMenu("own.3", { title: "Who am I", needsDialog: true, uses: usesFixture({ env: ["USER"] }) }),
    ];
    const { host, caret } = mount("dev");
    const group = host.querySelector('[data-part="new-split"]');
    expect(group?.getAttribute("role")).toBe("group");
    expect(caret()?.getAttribute("aria-label")).toBe("New from a prepared conversation");
    expect(caret()?.getAttribute("aria-haspopup")).toBe("menu");
    caret()?.click();
    expect(menuRequest()).toMatchObject({ workspace: "dev", place: "new-menu", only: "prepared" });
    const menu = document.querySelector<HTMLElement>('[data-menu-place="new-menu"]');
    expect(menu?.getAttribute("aria-label")).toBe("Prepared conversations");
    const items = [...(menu?.querySelectorAll<HTMLElement>("[data-menu-item]") ?? [])];
    expect(items.map((i) => i.dataset.menuItem)).toEqual(["prepared.own.1", "prepared.own.2", "prepared.own.3", "prepared.configure"]);
    expect(items[0]?.textContent).toContain("claude · asks 2 things");
    expect(items[1]?.textContent).toContain("gemini · opens in the composer");
    expect(items[2]?.textContent).toContain("shows the message first");
    expect(items[3]?.textContent).toContain("Configure prepared conversations…");
  });

  it("passes the place, the selection read as the menu opened and the open file to the pick", () => {
    h.presets = [onNewMenu("own.1")];
    h.file = "src/a.rs";
    const { host, caret } = mount("dev");
    const area = document.createElement("main");
    area.id = "work-area";
    area.textContent = "selected words";
    host.append(area);
    const range = document.createRange();
    range.selectNodeContents(area);
    window.getSelection()?.addRange(range);
    caret()?.click();
    window.getSelection()?.removeAllRanges();
    document.querySelector<HTMLElement>('[data-menu-item="prepared.own.1"]')?.click();
    expect(h.picks).toEqual([{ id: "own.1", place: { workspace: "dev", place: "new-menu", context: {}, selection: "selected words", file: "src/a.rs" } }]);
    expect(menuRequest()).toBeNull();
  });
});

describe("the wand with one preset", () => {
  it("starts it at once with the place, the facts and the open file", () => {
    h.presets = [presetFixture("own.1", { places: ["start"], uses: usesFixture() })];
    h.file = "b.md";
    const onStarted = vi.fn();
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(WandButton, { workspace: "dev", place: "start", context: { k: "v" }, owner: null, onStarted }), host);
    host.querySelector<HTMLButtonElement>('[data-action="prepared-wand"]')?.click();
    expect(h.picks).toEqual([{ id: "own.1", place: { workspace: "dev", place: "start", context: { k: "v" }, file: "b.md", onStarted } }]);
  });
});
