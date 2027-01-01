// @vitest-environment jsdom
// Settings › Prepared conversations as the person left it (ui/settings/preparedKept.ts,
// keptPlace.ts): the open editor is in the address and comes back after a switch of page or a
// restart, with its unsaved form; Cancel drops both; a draft never shows on another preset and goes
// with its preset; the list's filter is kept; what storage holds is read back only when valid.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { resetKeptMemory } from "../src/state/keptCells";
import type { PresetList } from "../src/state/preparedPresets";
import { currentSearch, navigate } from "../src/state/router";
import { presetDrafts, readPresetFilter, readPresetForm } from "../src/ui/settings/preparedKept";
import { resetKept } from "./keptReset";
import { answer, stubPage, type, validCheck } from "./preparedEditorMount";
import { presetFixture, type PresetFixture } from "./preparedFixtures";

const request = vi.hoisted(() => vi.fn<(method: string, params: unknown) => Promise<unknown>>((method) => {
  if (method === "prepared.check") return Promise.resolve(validCheck());
  return new Promise(() => undefined);
}));
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, { request });
  return real;
});
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "ready", data: { plugins: {} }, error: null }),
}));
const presetList = vi.hoisted((): { set: (list: PresetList | undefined) => void } => ({ set: () => undefined }));
vi.mock("../src/state/preparedPresets", async (importOriginal) => {
  const { createSignal } = await import("solid-js");
  const [list, setList] = createSignal<PresetList | undefined>(undefined);
  presetList.set = (l) => { setList(() => l); };
  return { ...(await importOriginal<object>()), usePresetList: () => list, takeList: () => undefined };
});
vi.mock("../src/ui/settings/WorkspaceScope", () => ({ WorkspaceScope: () => null }));

const { PreparedConversations } = await import("../src/ui/settings/PreparedConversations");

let dispose: (() => void) | undefined;
beforeAll(stubPage);
const unmount = () => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; };
afterEach(() => {
  unmount();
  presetList.set(undefined);
  resetKept();
});

function mount(presets: PresetFixture[]): void {
  presetList.set({ presets, gone: [], wandHidden: [], error: null });
  const host = document.createElement("div");
  document.body.append(host);
  const snapshot = { workspace: { slug: "dev", name: "Dev" } } as unknown as WorkspaceSnapshot;
  dispose = render(() => createComponent(PreparedConversations, { snapshot }), host);
}
/** Another Settings page, then this one again: its address comes without its parameters. */
function switchPageAndBack(presets: PresetFixture[]): void {
  unmount();
  navigate(window.location.pathname, { replace: true, exact: true });
  mount(presets);
}

const button = (id: string, act: string) => document.querySelector<HTMLButtonElement>(`[data-preset="${id}"] [data-action="${act}"]`);
const editing = () => document.querySelector("[data-preset-editing]")?.getAttribute("data-preset-editing");
const title = () => document.querySelector<HTMLInputElement>('[data-field="title"]');
const stored = () => Object.keys(localStorage).filter((k) => k.includes("settings.prepared.draft"));
const presets = [presetFixture("own.1", { title: "First" }), presetFixture("own.2", { title: "Second" })];

describe("the open editor", () => {
  it("is in the address, and comes back with its unsaved form after a switch of page and a restart", () => {
    mount(presets);
    button("own.1", "preset-edit")?.click();
    expect(new URLSearchParams(currentSearch()).get("preset")).toBe("own.1");
    type(title(), "First, changed");
    switchPageAndBack(presets);
    expect(editing()).toBe("own.1");
    expect(title()?.value).toBe("First, changed");
    presetDrafts.flush();
    unmount();
    resetKeptMemory();
    mount(presets);
    expect(title()?.value).toBe("First, changed");
  });

  it("drops the draft and the address's preset on Cancel, and shows a draft on its own preset only", () => {
    mount(presets);
    button("own.1", "preset-edit")?.click();
    type(title(), "First, changed");
    document.querySelector<HTMLButtonElement>('[data-action="preset-cancel"]')?.click();
    answer("preset-discard", "Discard")?.click();
    expect(editing()).toBeUndefined();
    expect(currentSearch()).not.toContain("preset");
    expect(stored()).toEqual([]);
    button("own.2", "preset-edit")?.click();
    expect(title()?.value).toBe("Second");
    switchPageAndBack(presets);
    expect(editing()).toBe("own.2");
  });

  it("closes silently when its preset is gone, and its draft goes with it", () => {
    mount(presets);
    button("own.1", "preset-edit")?.click();
    type(title(), "First, changed");
    presetDrafts.flush();
    expect(stored()).toHaveLength(1);
    unmount();
    mount([presets[1] as PresetFixture]);
    expect(editing()).toBeUndefined();
    expect(document.querySelector('[data-part="preset-gone"]')).toBeNull();
    expect(stored()).toEqual([]);
  });

  it("keeps the list's filter", () => {
    const two = [presetFixture("own.1", { place: "start" }), presetFixture("own.2", { place: "new-menu" })];
    mount(two);
    document.querySelector<HTMLButtonElement>('[data-filter-place="start"]')?.click();
    expect(document.querySelector('[data-preset="own.2"]')).toBeNull();
    switchPageAndBack(two);
    expect(document.querySelector('[data-preset="own.1"]')).not.toBeNull();
    expect(document.querySelector('[data-preset="own.2"]')).toBeNull();
  });
});

describe("reading what storage holds", () => {
  const form = { title: "T", icon: "wand", places: ["start"], prompt: "Hi", agent: "", provider: "", model: "", effort: "", inputs: [
    { key: "in-1", name: "a", label: "", type: "text", choices: "", defaultText: "", defaultFlag: false, required: false },
  ] };
  it("reads a form back with keys of its own, and refuses anything else", () => {
    expect(readPresetForm(form)?.inputs[0]?.key).toBe("kept-0");
    expect(readPresetForm({ ...form, inputs: [{ ...form.inputs[0], type: "nope" }] })).toBeUndefined();
    expect(readPresetForm({ ...form, places: [3] })).toBeUndefined();
    expect(readPresetForm("x")).toBeUndefined();
  });
  it("reads a filter back", () => {
    expect(readPresetFilter({ kind: "place", place: "start" })).toEqual({ kind: "place", place: "start" });
    expect(readPresetFilter({ kind: "hidden" })).toEqual({ kind: "hidden" });
    expect(readPresetFilter({ kind: "place" })).toBeUndefined();
  });
});
