// @vitest-environment jsdom
// Settings › Prepared conversations' page against what happens meanwhile: the Start dialog's "Edit
// this prepared conversation" while an editor holds changes asks first, as leaving does; another
// workspace picked ends the busy state, and a write's late answer from the last one neither ends
// the new one's busy state nor closes the editor opened since.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { requestPresetEdit } from "../src/state/preparedDialog";
import type { PresetList } from "../src/state/preparedPresets";
import { answer, dialog, saveOn, stubPage, type, validCheck } from "./preparedEditorMount";
import { presetFixture, type PresetFixture } from "./preparedFixtures";
import { resetKept } from "./keptReset";

/** The `prepared.set` calls not answered yet, oldest first. */
const pending = vi.hoisted((): { resolve: () => void }[] => []);
const request = vi.hoisted(() => vi.fn<(method: string, params: unknown) => Promise<unknown>>((method) => {
  if (method === "prepared.set") {
    return new Promise((resolve) => { pending.push({ resolve: () => { resolve({ presets: [], gone: [], wandHidden: [], added: [] }); } }); });
  }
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
/** Where a write's answer lands: called once the answer came, whichever workspace is shown then. */
const takeList = vi.hoisted(() => vi.fn());
vi.mock("../src/state/preparedPresets", async (importOriginal) => {
  const { createSignal: signal } = await import("solid-js");
  const [list, setList] = signal<PresetList | undefined>(undefined);
  presetList.set = (l) => { setList(() => l); };
  return { ...(await importOriginal<object>()), usePresetList: () => list, takeList };
});
/** Lets the promise callbacks queued after an answer run: one turn of the event loop, no timing. */
const settle = () => new Promise<void>((resolve) => { setTimeout(resolve, 0); });
vi.mock("../src/ui/settings/WorkspaceScope", () => ({ WorkspaceScope: () => null }));

const { PreparedConversations } = await import("../src/ui/settings/PreparedConversations");

let dispose: (() => void) | undefined;
beforeAll(stubPage);
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  request.mockClear();
  takeList.mockClear();
  pending.length = 0;
  presetList.set(undefined);
  resetKept();
});

const snapshotOf = (slug: string) => ({ workspace: { slug, name: slug } }) as unknown as WorkspaceSnapshot;

/** Mounts the page on workspace `dev`; answers the setter of the workspace shown. */
function mount(presets: PresetFixture[]): (slug: string) => void {
  presetList.set({ presets, gone: [], wandHidden: [], error: null });
  const [snapshot, setSnapshot] = createSignal(snapshotOf("dev"));
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(PreparedConversations, { get snapshot() { return snapshot(); } }), host);
  return (slug) => { setSnapshot(snapshotOf(slug)); };
}

const button = (id: string, act: string) => document.querySelector<HTMLButtonElement>(`[data-preset="${id}"] [data-action="${act}"]`);
const editing = () => document.querySelector("[data-preset-editing]")?.getAttribute("data-preset-editing");
const title = () => document.querySelector<HTMLInputElement>('[data-field="title"]');
const presets = [presetFixture("own.1", { title: "First" }), presetFixture("own.2", { title: "Second" })];

describe("Edit this prepared conversation, with an editor open", () => {
  it("asks before dropping the open editor's changes, and switches once they are discarded", () => {
    mount(presets);
    button("own.1", "preset-edit")?.click();
    type(title(), "First, changed");
    requestPresetEdit("dev", "own.2");
    expect(dialog("preset-discard")?.hasAttribute("open")).toBe(true);
    expect(editing()).toBe("own.1");
    answer("preset-discard", "Discard")?.click();
    expect(editing()).toBe("own.2");
  });

  it("keeps the same preset open with its changes, and switches at once from an unchanged one", () => {
    mount(presets);
    button("own.1", "preset-edit")?.click();
    type(title(), "First, changed");
    requestPresetEdit("dev", "own.1");
    expect(dialog("preset-discard")?.hasAttribute("open")).toBe(false);
    expect(title()?.value).toBe("First, changed");
    answer("preset-discard", "Discard")?.click();
    type(title(), "First");
    requestPresetEdit("dev", "own.2");
    expect(editing()).toBe("own.2");
  });
});

describe("another workspace picked while a write is on its way", () => {
  it("ends the busy state, and the last workspace's late answer does not end the new one's", async () => {
    const show = mount(presets);
    button("own.1", "preset-show")?.click();
    await vi.waitFor(() => { expect(pending).toHaveLength(1); });
    expect(button("own.1", "preset-show")?.disabled).toBe(true);
    show("other");
    expect(button("own.1", "preset-show")?.disabled).toBe(false);
    button("own.1", "preset-show")?.click();
    await vi.waitFor(() => { expect(pending).toHaveLength(2); });
    pending[0]?.resolve();
    await vi.waitFor(() => { expect(takeList).toHaveBeenCalledWith("dev", expect.anything()); });
    await settle();
    expect(button("own.1", "preset-show")?.disabled).toBe(true);
    pending[1]?.resolve();
    await vi.waitFor(() => { expect(button("own.1", "preset-show")?.disabled).toBe(false); });
  });

  it("a late save answer does not close the editor opened in the new workspace", async () => {
    const show = mount(presets);
    button("own.1", "preset-edit")?.click();
    await vi.waitFor(() => { expect(saveOn()).toBe(true); });
    document.querySelector<HTMLButtonElement>('[data-action="preset-save"]')?.click();
    await vi.waitFor(() => { expect(pending).toHaveLength(1); });
    show("other");
    expect(editing()).toBeUndefined();
    button("own.2", "preset-edit")?.click();
    expect(editing()).toBe("own.2");
    pending[0]?.resolve();
    await vi.waitFor(() => { expect(takeList).toHaveBeenCalledWith("dev", expect.anything()); });
    await settle();
    expect(editing()).toBe("own.2");
  });
});
