// @vitest-environment jsdom
// The conversation list's split ＋ New, drawn (mockup 1A): the ＋ part always, the ▾ part only when
// a visible preset lists the New menu among its places and the person left it on; its entries say
// whether they ask for something or open in the composer; Manage… goes to Settings.

import type { PreparedPreset } from "@bindings/PreparedPreset";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const h = vi.hoisted(() => ({
  presets: [] as unknown[],
  wandHidden: false,
  runs: [] as string[],
  navigated: [] as string[],
}));

vi.mock("../src/state/plugins", () => ({
  usePlugins: () => () => ({ status: "ready", data: { plugins: {} }, error: null }),
  workFacts: () => ({ file: null }),
}));
vi.mock("../src/state/preparedPresets", () => ({
  usePresets: () => () => h.presets,
  wandHiddenAt: () => h.wandHidden,
}));
vi.mock("../src/state/preparedStart", () => ({
  runPreset: (_place: unknown, item: { id: string }) => { h.runs.push(item.id); return Promise.resolve(); },
}));
vi.mock("../src/state/router", () => ({
  navigate: (to: string) => { h.navigated.push(to); },
  settingsHref: (page: string, ws: string) => `/settings/${page}?ws=${ws}`,
}));

const { NewMenu, newMenuDetail } = await import("../src/ui/dock/NewMenu");

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  h.presets = [];
  h.wandHidden = false;
  h.runs.length = 0;
  h.navigated.length = 0;
});

function preset(id: string, over: Partial<PreparedPreset> = {}): PreparedPreset {
  return {
    id, plugin: "own", place: "new-menu", places: ["new-menu"], title: id, prompt: "x", syntax: "jinja", inputs: [], needsDialog: false, needs: [],
    priority: 0, hidden: false, edited: false, missing: [], ...over,
  };
}

function mount(workspace: string | null = "dev") {
  const onNew = vi.fn();
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(NewMenu, { workspace, onNew }), host);
  return { onNew };
}

const plus = () => document.querySelector<HTMLButtonElement>('[data-action="new-conversation"]');
const caret = () => document.querySelector<HTMLButtonElement>('[data-action="new-menu"]');
const entry = (id: string) => document.querySelector<HTMLElement>(`[data-menu-item="${id}"]`);

describe("＋ New", () => {
  it("keeps its meaning, and has no ▾ without a preset at the New menu, on Home or with the part switched off", () => {
    const { onNew } = mount();
    plus()?.click();
    expect(onNew).toHaveBeenCalledTimes(1);
    expect(caret()).toBeNull();
    dispose?.();
    h.presets = [preset("own.1", { places: ["start"], place: "start" })];
    mount();
    expect(caret()).toBeNull();
    dispose?.();
    h.presets = [preset("own.1")];
    mount(null);
    expect(caret()).toBeNull();
    dispose?.();
    h.wandHidden = true;
    mount();
    expect(caret()).toBeNull();
    expect(plus()).not.toBeNull();
  });
});

describe("the ▾ menu", () => {
  it("lists the presets of the New menu, each saying what it does, and runs the one picked", () => {
    h.presets = [
      preset("own.1", { title: "Review ticket", needsDialog: true, inputs: [{ name: "a", type: "text" }, { name: "b", type: "text" }], choice: { agent: "claude" } }),
      preset("own.2", { title: "Standup", choice: { agent: "gemini" } }),
      preset("own.3", { title: "Hidden", hidden: true }),
      preset("own.4", { title: "Elsewhere", places: ["start"], place: "start" }),
    ];
    mount();
    caret()?.click();
    expect(entry("prepared.own.1")?.textContent).toContain("Review ticket");
    expect(entry("prepared.own.1")?.textContent).toContain("claude · asks 2 things");
    expect(entry("prepared.own.2")?.textContent).toContain("gemini · opens in the composer");
    expect(entry("prepared.own.3")).toBeNull();
    expect(entry("prepared.own.4")).toBeNull();
    entry("prepared.own.2")?.click();
    expect(h.runs).toEqual(["prepared.own.2"]);
  });

  it("greys an entry whose place lacks a fact, and goes to Settings with Manage…", () => {
    h.presets = [preset("own.1", { needs: [{ place: "new-menu", facts: ["message"] }] })];
    mount();
    caret()?.click();
    expect(entry("prepared.own.1")?.hasAttribute("disabled") || entry("prepared.own.1")?.getAttribute("aria-disabled") === "true").toBe(true);
    expect(entry("prepared.own.1")?.textContent).toContain("needs message");
    entry("prepared.manage")?.click();
    expect(h.navigated).toEqual(["/settings/workspace/prepared-conversations?ws=dev"]);
  });
});

describe("newMenuDetail", () => {
  const item = (over: Partial<PreparedPreset>) => ({ preset: preset("own.1", over) }) as unknown as Parameters<typeof newMenuDetail>[0];
  it("says one thing, a dialog with nothing to fill, or the composer, after the agent when there is one", () => {
    expect(newMenuDetail(item({ needsDialog: true, inputs: [{ name: "a", type: "text" }] }))).toBe("asks 1 thing");
    expect(newMenuDetail(item({ needsDialog: true }))).toBe("opens a dialog");
    expect(newMenuDetail(item({ choice: { agent: "claude" } }))).toBe("claude · opens in the composer");
  });
});
