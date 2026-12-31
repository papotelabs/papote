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
});

const preset = (id: string, over: Partial<PreparedPreset> = {}): PreparedPreset => ({
  id, plugin: id.split(".")[0] ?? "own", place: "start", places: ["start"], title: id, prompt: "Hi", syntax: "jinja", inputs: [], needsDialog: false, needs: [],
  priority: 0, hidden: false, edited: false, missing: [], ...over,
});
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
    mount([preset("files.a", { place: "files.editor-selection", places: ["files.editor-selection"] })]);
    const pill = document.querySelector('[data-preset="files.a"] [data-part="place"]');
    expect(pill?.textContent).toBe("Files: editor selection");
    expect(pill?.getAttribute("title")).toBe("files.editor-selection");
    expect(document.querySelector('[data-filter-place="files.editor-selection"]')?.textContent).toContain("Files: editor selection");
  });

  it("draws one badge per place, a Start badge for one that asks, and its variables", () => {
    mount([preset("own.1", {
      places: ["new-menu", "start"],
      needsDialog: true,
      prompt: "Hi {{ env.GITHUB_USER }} {{ papote.branch }} {{ papote.date }} {{ input.t }}",
      inputs: [{ name: "t", type: "text" }, { name: "u", type: "bool" }],
    })]);
    const row = '[data-preset="own.1"] ';
    expect([...document.querySelectorAll(`${row}[data-part="place"]`)].map((p) => p.textContent)).toEqual(["New menu", "Start (new conversation)"]);
    expect(document.querySelector(`${row}[data-part="start"]`)?.textContent).toBe("Start");
    expect(document.querySelector(`${row}[data-part="variables"]`)?.textContent).toBe("1 env2 Papote2 inputs");
  });

  it("counts no variable in a prompt still in the old syntax, and no Start badge for one that opens in the composer", () => {
    mount([preset("files.a", { syntax: "legacy", prompt: "{path} env.X", inputs: [] })]);
    expect(document.querySelector('[data-preset="files.a"] [data-part="variables"]')?.textContent).toBe("");
    expect(document.querySelector('[data-preset="files.a"] [data-part="start"]')).toBeNull();
  });

  it("gives the New menu a wand switch of its own, and the plugins' note says they cannot read the machine", () => {
    mount([preset("own.1", { places: ["new-menu"] }), preset("files.a")]);
    expect(document.querySelector('[data-wand-place="new-menu"] [role="switch"]')?.getAttribute("aria-label")).toContain("＋ New");
    expect(notes().at(-1)).toContain("machine's variables");
  });

  it("offers an example in the empty state, which adds one of the person's own", async () => {
    mount([]);
    presetList.set({ presets: [], gone: [], wandHidden: [], error: null });
    document.querySelector<HTMLButtonElement>('[data-action="preset-example"]')?.click();
    await vi.waitFor(() => {
      expect(request.mock.calls.some(([method, params]) => method === "prepared.set"
        && JSON.stringify(params).includes('"places":["new-menu"]'))).toBe(true);
    });
  });
});
