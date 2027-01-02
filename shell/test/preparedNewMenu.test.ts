// @vitest-environment jsdom
// The conversation list's split ＋ New button (ui/prepared/NewButton.tsx) and the menu its ▾ part
// opens (ui/plugins/ShellMenu.tsx at `new-menu`): a ▾ part in a workspace with or without a preset
// there, none outside a workspace or with the place's switch off; the list says each preset's
// setup and how it starts, then Configure…; empty, it stays open to say so; a pick passes the
// place, the open tab's selection and the open file. And the wand (ui/plugins/WandButton.tsx): a
// single preset starts at once with the same; its empty list closes.

import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { presetFixture, usesFixture, type PresetFixture } from "./preparedFixtures";

interface Hoisted {
  setPresets: (list: unknown[] | undefined) => void;
  hidden: string[];
  file: string | null;
  picks: { place: Record<string, unknown>; id: string }[];
}

const h = vi.hoisted((): Hoisted => ({
  /** Set by the preparedPresets mock below, once it loads. */
  setPresets: () => undefined,
  hidden: [],
  file: null,
  picks: [],
}));

vi.mock("../src/state/preparedPresets", async () => {
  const { createSignal: signal } = await import("solid-js");
  const [list, setList] = signal<unknown[] | undefined>([]);
  h.setPresets = (l) => { setList(() => l); };
  return {
    usePresets: () => list,
    wandHiddenAt: (_ws: string, place: string) => h.hidden.includes(place),
  };
});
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
const { closeShellMenu, menuRequest, openShellMenu } = await import("../src/state/shellMenu");
const { settingsHref } = await import("../src/state/router");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
beforeEach(() => {
  h.setPresets([]);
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

const newMenu = () => document.querySelector<HTMLElement>('[data-menu-place="new-menu"]');

describe("the split ＋ New button", () => {
  it("has its ▾ part in a workspace with no preset at the New menu", () => {
    h.setPresets([presetFixture("own.1", { places: ["start"] })]);
    const { host, caret, onNew } = mount("dev");
    expect(caret()?.getAttribute("aria-label")).toBe("New conversation menu");
    host.querySelector<HTMLButtonElement>('[data-action="new-conversation"]')?.click();
    expect(onNew).toHaveBeenCalledTimes(1);
  });

  it("opens, outside a workspace, a menu of the New items alone: no preset, no Configure…", () => {
    h.setPresets([onNewMenu("own.2")]);
    const home = mount(null);
    home.caret()?.click();
    const items = [...document.querySelectorAll<HTMLElement>("#new-home-menu [data-menu-item]")];
    expect(items.map((i) => i.dataset.menuItem)).toEqual(["shell.new-conversation", "shell.new-secret"]);
    expect(menuRequest()).toBeNull();
    items[0]?.click();
    expect(home.onNew).toHaveBeenCalledTimes(1);
  });

  it("keeps the New items, and leaves the presets out, with the place switched off", () => {
    h.setPresets([onNewMenu("own.2")]);
    h.hidden = ["new-menu"];
    const { caret } = mount("dev");
    caret()?.click();
    expect(menuRequest()).toMatchObject({ workspace: "dev", noPrepared: true });
    const items = [...(newMenu()?.querySelectorAll<HTMLElement>("[data-menu-item]") ?? [])];
    expect(items.map((i) => i.dataset.menuItem)).toEqual(["shell.new-conversation", "shell.new-secret"]);
    expect(newMenu()?.textContent).not.toContain("Prepared conversations");
    expect(newMenu()?.textContent).not.toContain("Loading…");
  });

  it("keeps the empty New menu open: its head, a line saying so and Configure…, which opens the settings page", () => {
    const { caret } = mount("dev");
    caret()?.click();
    const menu = newMenu();
    expect(menuRequest()).not.toBeNull();
    expect(menu?.textContent).toContain("Prepared conversations");
    expect(menu?.querySelector('[data-part="prepared-none"]')?.textContent).toBe("None in this menu yet");
    expect(menu?.getAttribute("aria-describedby")).toBe(menu?.querySelector('[data-part="prepared-none"]')?.id);
    expect(menu?.textContent).not.toContain("Loading…");
    const items = [...(menu?.querySelectorAll<HTMLElement>("[data-menu-item]") ?? [])];
    expect(items.map((i) => i.dataset.menuItem)).toEqual(["shell.new-conversation", "shell.new-secret", "prepared.configure"]);
    items[2]?.click();
    expect(menuRequest()).toBeNull();
    expect(window.location.pathname).toBe(new URL(settingsHref("workspace/prepared-conversations", "dev"), window.location.href).pathname);
  });

  it("shows Loading… under the New items while the list is read, then the empty line; the focus stays on the first item", async () => {
    h.setPresets(undefined);
    const { caret } = mount("dev");
    caret()?.click();
    expect(newMenu()?.textContent).toContain("Loading…");
    expect(newMenu()?.querySelector('[data-part="prepared-none"]')).toBeNull();
    const first = newMenu()?.querySelector('[data-menu-item="shell.new-conversation"]');
    await vi.waitFor(() => { expect(document.activeElement).toBe(first); });
    h.setPresets([]);
    expect(menuRequest()).not.toBeNull();
    expect(newMenu()?.textContent).not.toContain("Loading…");
    expect(newMenu()?.querySelector('[data-part="prepared-none"]')).not.toBeNull();
    expect(document.activeElement).toBe(first);
  });

  it("closes another place's empty wand list", () => {
    mount("dev");
    openShellMenu({ workspace: "dev", place: "start", context: {}, owner: null, at: { x: 0, y: 0 }, returnFocus: null, only: "prepared" });
    expect(menuRequest()).toBeNull();
    expect(document.querySelector('[data-menu-place="start"]')).toBeNull();
  });

  it("opens the New menu's presets: setup and how each starts, then Configure…", () => {
    h.setPresets([
      onNewMenu("own.1", { title: "Review ticket", choice: { agent: "claude" }, inputs: [{ name: "t", type: "text" }, { name: "u", type: "bool" }] }),
      onNewMenu("own.2", { title: "Standup", choice: { provider: "gemini" } }),
      onNewMenu("own.3", { title: "Who am I", needsDialog: true, uses: usesFixture({ env: ["USER"] }) }),
    ]);
    const { host, caret } = mount("dev");
    const group = host.querySelector('[data-part="new-split"]');
    expect(group?.getAttribute("role")).toBe("group");
    expect(caret()?.getAttribute("aria-label")).toBe("New conversation menu");
    expect(caret()?.getAttribute("title")).toBe("New conversation menu");
    expect(caret()?.getAttribute("aria-haspopup")).toBe("menu");
    // Filled as the ＋ part is: the two halves read as one button.
    expect(caret()?.classList.contains("bg-accent")).toBe(true);
    caret()?.click();
    expect(menuRequest()).toMatchObject({ workspace: "dev", place: "new-menu", only: "prepared" });
    const menu = document.querySelector<HTMLElement>('[data-menu-place="new-menu"]');
    expect(menu?.getAttribute("aria-label")).toBe("New conversation menu");
    const items = [...(menu?.querySelectorAll<HTMLElement>("[data-menu-item]") ?? [])];
    expect(items.map((i) => i.dataset.menuItem)).toEqual(["shell.new-conversation", "shell.new-secret", "prepared.own.1", "prepared.own.2", "prepared.own.3", "prepared.configure"]);
    expect(items[2]?.textContent).toContain("claude · asks 2 things");
    expect(items[3]?.textContent).toContain("gemini · opens in the composer");
    expect(items[4]?.textContent).toContain("shows the message first");
    expect(items[5]?.textContent).toContain("Configure prepared conversations…");
  });

  it("passes the place, the selection read as the menu opened and the open file to the pick", () => {
    h.setPresets([onNewMenu("own.1")]);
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
    h.setPresets([presetFixture("own.1", { places: ["start"], uses: usesFixture() })]);
    h.file = "b.md";
    const onStarted = vi.fn();
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(WandButton, { workspace: "dev", place: "start", context: { k: "v" }, owner: null, onStarted }), host);
    host.querySelector<HTMLButtonElement>('[data-action="prepared-wand"]')?.click();
    expect(h.picks).toEqual([{ id: "own.1", place: { workspace: "dev", place: "start", context: { k: "v" }, file: "b.md", onStarted } }]);
  });
});
