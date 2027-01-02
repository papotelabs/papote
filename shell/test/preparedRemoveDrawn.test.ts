// @vitest-environment jsdom
// Settings › Prepared conversations' list, drawn: Delete of one of the person's own and Forget of
// a gone one's changes ask first, naming it, and remove only the one asked about once confirmed;
// the plugins' sentence shows once, naming Reset only when a Reset is there; places are in words.

import type { GonePreset } from "@bindings/GonePreset";
import type { PluginView } from "@bindings/PluginView";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { PresetList } from "../src/state/preparedPresets";
import { presetFixture, type PresetFixture } from "./preparedFixtures";
import { resetKept } from "./keptReset";

const request = vi.hoisted(() => vi.fn<(method: string, params: unknown) => Promise<unknown>>((method) => {
  if (method === "prepared.delete") return Promise.resolve({ presets: [], gone: [], wandHidden: [] });
  return new Promise(() => undefined);
}));
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, { request });
  return real;
});
const files = { id: "files", name: "Files", added: { addedAt: 1 }, tabs: [], panes: [], menus: [] } as unknown as PluginView;
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "ready", data: { plugins: { files } }, error: null }),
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
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  request.mockClear();
  presetList.set(undefined);
  resetKept();
});

const preset = (id: string, over: Partial<PresetFixture> = {}): PreparedPreset => presetFixture(id, { place: "start", title: id, prompt: "Hi", ...over });
const gone: GonePreset = { id: "wiki.update", change: { title: "Update the page" } };

function mount(presets: PreparedPreset[]): void {
  presetList.set({ presets, gone: [gone], wandHidden: [], error: null });
  const host = document.createElement("div");
  document.body.append(host);
  const snapshot = { workspace: { slug: "dev", name: "Dev" } } as unknown as WorkspaceSnapshot;
  dispose = render(() => createComponent(PreparedConversations, { snapshot }), host);
}

const dialog = () => document.querySelector<HTMLElement>('[data-node="preset-remove"]');
const answer = (label: string) =>
  [...(dialog()?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((b) => b.textContent.trim() === label);
const removed = () => request.mock.calls.filter(([method]) => method === "prepared.delete").map(([, params]) => params);

describe("removing from the list", () => {
  it("asks before deleting one of the person's own, and Cancel deletes nothing", async () => {
    mount([preset("own.1", { title: "Mine" }), preset("own.2", { title: "Other" })]);
    const trash = document.querySelector<HTMLButtonElement>('[data-preset="own.1"] [data-action="preset-delete"]');
    expect(trash?.getAttribute("aria-haspopup")).toBe("dialog");
    trash?.click();
    expect(dialog()?.textContent).toContain("Delete “Mine”?");
    expect(dialog()?.textContent).toContain("Dev");
    answer("Cancel")?.click();
    expect(removed()).toEqual([]);
    trash?.click();
    answer("Delete")?.click();
    await vi.waitFor(() => { expect(removed()).toEqual([{ workspace: "dev", ids: ["own.1"] }]); });
  });

  it("asks before forgetting the changes of a gone one, naming it and its plugin", async () => {
    mount([]);
    document.querySelector<HTMLButtonElement>('[data-action="preset-forget"]')?.click();
    expect(dialog()?.textContent).toContain("Forget your changes of “Update the page”?");
    expect(dialog()?.textContent).toContain("wiki");
    answer("Forget")?.click();
    await vi.waitFor(() => { expect(removed()).toEqual([{ workspace: "dev", ids: ["wiki.update"] }]); });
  });

  it("closes the question when what it names changes or goes meanwhile, deleting nothing", () => {
    mount([preset("own.1", { title: "Mine" })]);
    const open = () => { document.querySelector<HTMLButtonElement>('[data-preset="own.1"] [data-action="preset-delete"]')?.click(); };
    open();
    const del = answer("Delete");
    // Another window put another preset under that id: the question about "Mine" is gone.
    presetList.set({ presets: [preset("own.1", { title: "Someone else's" })], gone: [gone], wandHidden: [], error: null });
    expect(dialog()?.textContent ?? "").not.toContain("Mine");
    del?.click();
    open();
    presetList.set({ presets: [], gone: [gone], wandHidden: [], error: null });
    expect(dialog()?.textContent ?? "").not.toContain("Someone else's");
    expect(removed()).toEqual([]);
  });
});

describe("the list's words", () => {
  const notes = () => [...document.querySelectorAll('[data-part="group-note"]')].map((n) => n.textContent);

  it("says the plugins' sentence once, naming Reset only when a changed one has it", () => {
    mount([preset("files.a"), preset("docker.b")]);
    expect(notes()).toHaveLength(1);
    expect(notes()[0]).not.toContain("Reset");
    dispose?.();
    document.body.innerHTML = "";
    mount([preset("files.a"), preset("docker.b", { edited: true })]);
    expect(notes()[0]).toContain("Reset");
  });

  it("names a place in words, its id in the tooltip", () => {
    mount([preset("files.a", { place: "files.editor-selection" })]);
    const pill = document.querySelector('[data-preset="files.a"] [data-part="place"]');
    expect(pill?.textContent).toBe("Files: editor selection");
    expect(pill?.getAttribute("title")).toBe("files.editor-selection");
    expect(document.querySelector('[data-filter-place="files.editor-selection"]')?.textContent).toContain("Files: editor selection");
  });
});
