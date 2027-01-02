// @vitest-environment jsdom
// Settings › Prepared conversations' list, drawn (wiki: Prepared conversations › Screens › 4): a
// badge per place, the Variables (env in the warning tone, only on the person's own), the filter
// counting a preset at each of its places, the New menu's own switch, the plugins' note, hiding
// that keeps the places, inputs and syntax, the empty state's example, and the Start dialog's
// "Edit this prepared conversation".

import type { PluginView } from "@bindings/PluginView";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { requestPresetEdit } from "../src/state/preparedDialog";
import type { PresetList } from "../src/state/preparedPresets";
import { presetFixture, usesFixture, type PresetFixture } from "./preparedFixtures";
import { resetKept } from "./keptReset";

const request = vi.hoisted(() => vi.fn<(method: string, params: unknown) => Promise<unknown>>((method) => {
  if (method === "prepared.set") return Promise.resolve({ presets: [], gone: [], wandHidden: [], added: [] });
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
  Element.prototype.scrollIntoView = function scrollIntoView() { /* jsdom draws nothing */ };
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

function mount(presets: PresetFixture[], wandHidden: string[] = []): void {
  presetList.set({ presets, gone: [], wandHidden, error: null });
  const host = document.createElement("div");
  document.body.append(host);
  const snapshot = { workspace: { slug: "dev", name: "Dev" } } as unknown as WorkspaceSnapshot;
  dispose = render(() => createComponent(PreparedConversations, { snapshot }), host);
}

const row = (id: string) => document.querySelector<HTMLElement>(`[data-preset="${id}"]`);
const inputs = [{ name: "ticket", type: "text" as const }, { name: "depth", type: "choice" as const, choices: ["a"] }];
const review = presetFixture("own.1", {
  title: "Review ticket", places: ["new-menu", "start"], inputs, syntax: "jinja",
  uses: usesFixture({ env: ["GITHUB_USER"], papote: ["branch", "date"], input: ["ticket", "depth"] }),
});

describe("the rows", () => {
  it("draws a badge per place and the variables the template uses", () => {
    mount([review, presetFixture("files.explain", { place: "conversation/message", uses: usesFixture({ papote: ["file"] }) })]);
    expect([...(row("own.1")?.querySelectorAll('[data-part="place"]') ?? [])].map((b) => b.textContent)).toEqual(["New menu (＋ New ▾)", "Start (new conversation)"]);
    const vars = row("own.1")?.querySelector('[data-part="variables"]');
    expect([...(vars?.children ?? [])].map((b) => b.textContent)).toEqual(["1 env", "2 Papote", "2 inputs"]);
    expect(vars?.querySelector('[data-tone="warning"]')?.textContent).toBe("1 env");
    expect(vars?.querySelector('[data-tone="warning"]')?.getAttribute("title")).toContain("GITHUB_USER");
    expect(row("files.explain")?.querySelector('[data-part="variables"]')?.textContent).toBe("1 Papote");
  });

  it("filters by place, counting a preset at each of its places", () => {
    mount([review, presetFixture("own.2", { place: "start" })]);
    const chipOf = (place: string) => document.querySelector<HTMLButtonElement>(`[data-filter-place="${place}"]`);
    expect(chipOf("start")?.textContent).toBe("Start (new conversation) · 2");
    expect(chipOf("new-menu")?.textContent).toBe("New menu (＋ New ▾) · 1");
    chipOf("new-menu")?.click();
    expect(row("own.1")).not.toBeNull();
    expect(row("own.2")).toBeNull();
  });

  it("hides a preset keeping its places, inputs and syntax", async () => {
    mount([review]);
    row("own.1")?.querySelector<HTMLButtonElement>('[data-action="preset-show"]')?.click();
    await vi.waitFor(() => { expect(request).toHaveBeenCalledWith("prepared.set", expect.anything()); });
    const sent = request.mock.calls.find(([m]) => m === "prepared.set")?.[1] as { workspace: string; presets: { id: string; preset: Record<string, unknown> }[] };
    expect(sent.workspace).toBe("dev");
    expect(sent.presets[0]?.id).toBe("own.1");
    expect(sent.presets[0]?.preset).toMatchObject({ places: ["new-menu", "start"], inputs, syntax: "jinja", hidden: true });
  });
});

describe("the page's words and switches", () => {
  it("says which presets send, that a plugin's cannot read the machine, and names the New menu's switch", async () => {
    mount([review, presetFixture("files.explain")], ["new-menu"]);
    expect(document.body.textContent).toContain("opens a dialog and sends the message when you press Start");
    const notes = [...document.querySelectorAll('[data-part="group-note"]')].map((n) => n.textContent);
    expect(notes[1]).toContain("A plugin's prepared conversation cannot use your machine's variables.");
    const sw = document.querySelector<HTMLButtonElement>('[data-wand-place="new-menu"] [data-action="wand-switch"]');
    expect(sw?.getAttribute("aria-label")).toBe("Show the split ▾ part of ＋ New (the New menu place)");
    expect(sw?.getAttribute("aria-checked")).toBe("false");
    sw?.click();
    await vi.waitFor(() => {
      expect(request).toHaveBeenCalledWith("prepared.set", { workspace: "dev", presets: [{ id: "place:new-menu", preset: {} }] });
    });
  });
});

describe("the empty state", () => {
  it("offers a new one and an example, which opens unsaved in the editor with an input", () => {
    mount([]);
    const empty = document.querySelector('[data-part="presets-empty"]');
    expect(empty?.textContent).toContain("No prepared conversation in Dev yet");
    expect(empty?.textContent).toContain("the blanks to fill in");
    document.querySelector<HTMLButtonElement>('[data-action="preset-example"]')?.click();
    const name = document.querySelector<HTMLInputElement>('[data-field="title"]');
    expect(name?.value).toBe("Review a ticket");
    expect(document.querySelector('[data-preset-editing="new"]')).not.toBeNull();
    expect(document.querySelectorAll("[data-input]")).toHaveLength(2);
    expect(request).not.toHaveBeenCalledWith("prepared.set", expect.anything());
  });

  it("lists the New menu's switch with no preset, since its ▾ part shows", () => {
    mount([]);
    const sw = document.querySelector<HTMLButtonElement>('[data-wand-place="new-menu"] [data-action="wand-switch"]');
    expect(sw?.getAttribute("aria-label")).toBe("Show the split ▾ part of ＋ New (the New menu place)");
    expect(sw?.getAttribute("aria-checked")).toBe("true");
  });
});

describe("Edit this prepared conversation", () => {
  it("opens the editor on the preset the Start dialog asked for, in its workspace only", () => {
    mount([review]);
    requestPresetEdit("other", "own.1");
    expect(document.querySelector("[data-preset-editing]")).toBeNull();
    requestPresetEdit("dev", "own.1");
    expect(document.querySelector('[data-preset-editing="own.1"]')).not.toBeNull();
  });
});
