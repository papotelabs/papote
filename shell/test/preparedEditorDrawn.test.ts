// @vitest-environment jsdom
// Settings › Prepared conversations › the editor, drawn: Save with faults shows each error under
// its field, tied to it, and focuses the first; Escape goes back to the list when nothing changed,
// asks before discarding changes, and leaves a select's Escape alone; so do Cancel and the frame's
// crumb, which ends with the editor's title while it is open; a setup select's error is tied to
// that select.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { Workspace } from "@bindings/Workspace";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { CHECK_DELAY_MS } from "../src/state/preparedDraft";
import { formOf, placesOf, type PresetForm } from "../src/state/preparedSettings";
import { PreparedEditor } from "../src/ui/settings/PreparedEditor";
import { lineStart } from "../src/ui/settings/PreparedPrompt";
import { subPlace } from "../src/ui/settings/SettingsCrumbs";

// The live check asks `prepared.render` with the draft: each test answers it.
const h = vi.hoisted(() => ({ render: vi.fn<(p: unknown) => Promise<unknown>>() }));
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, { request: (_method: string, params: unknown) => h.render(params) });
  return real;
});

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  Element.prototype.scrollIntoView = function scrollIntoView() { /* jsdom draws nothing */ };
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
beforeEach(() => {
  h.render.mockResolvedValue({ status: "rendered", text: "ok", env: [], papote: {}, inputs: [] });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  h.render.mockReset();
});

function mountEditor(preset: PreparedPreset | null = null) {
  const onSave = vi.fn<(form: PresetForm) => void>();
  const onCancel = vi.fn();
  const onTest = vi.fn<(form: PresetForm, preset: PreparedPreset | null) => void>();
  const [options, setOptions] = createSignal<ChoiceOptions | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const host = document.createElement("div");
  document.body.append(host);
  const workspace = { slug: "dev", name: "Dev" } as unknown as Workspace;
  dispose = render(() => createComponent(PreparedEditor, {
    preset, workspace, places: placesOf(undefined, [], []), pluginName: null, get options() { return options(); }, optionsError: null,
    busy: false, get error() { return error(); }, onSave, onReset: () => undefined, onCancel, onTest,
  }), host);
  return { host, onSave, onCancel, onTest, setOptions, setError };
}

function ownPreset(over: Partial<PreparedPreset> = {}): PreparedPreset {
  return {
    id: "own.1", plugin: "own", place: "start", places: ["start"], title: "Mine", prompt: "Hi {{ papote.workspace }}", syntax: "jinja",
    inputs: [], needsDialog: false, needs: [], priority: 0, hidden: false, edited: false, missing: [], ...over,
  };
}

const field = (name: string) => document.querySelector<HTMLElement>(`[data-field="${name}"]`);
const text = (name: string) => document.querySelector<HTMLInputElement | HTMLTextAreaElement>(`[data-field="${name}"]`);
const describedText = (el: Element | null) => document.getElementById(el?.getAttribute("aria-describedby") ?? "")?.textContent;
const escape = (on: Element | null) => { on?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); };
const type = (el: HTMLInputElement | HTMLTextAreaElement | null, value: string) => {
  if (!el) return;
  el.value = value;
  el.dispatchEvent(new InputEvent("input", { bubbles: true }));
};
const discard = () => document.querySelector('[data-node="preset-discard"]');
const answer = (label: string) =>
  [...(discard()?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((b) => b.textContent.trim() === label);

describe("the editor's errors", () => {
  it("shows each fault under its field, tied to it, and focuses the first on Save", async () => {
    const { onSave } = mountEditor();
    text("prompt")?.focus();
    document.querySelector<HTMLButtonElement>('[data-action="preset-save"]')?.click();
    const name = text("title");
    await vi.waitFor(() => { expect(document.activeElement).toBe(name); });
    expect(name?.getAttribute("aria-invalid")).toBe("true");
    expect(describedText(name)).toBe("Give it a name.");
    const prompt = text("prompt");
    expect(prompt?.getAttribute("aria-invalid")).toBe("true");
    expect(describedText(prompt)).toBe("Write the prompt.");
    expect(onSave).not.toHaveBeenCalled();
  });

  it("saves a form with no fault", () => {
    const { onSave } = mountEditor();
    type(text("title"), "Plan");
    type(text("prompt"), "Plan {{ papote.workspace }}");
    document.querySelector<HTMLButtonElement>('[data-action="preset-save"]')?.click();
    expect(onSave).toHaveBeenCalledWith({ ...formOf(null), title: "Plan", prompt: "Plan {{ papote.workspace }}" });
  });
});

const save = () => document.querySelector<HTMLButtonElement>('[data-action="preset-save"]');
const testButton = () => document.querySelector<HTMLButtonElement>('[data-action="preset-test"]');
const chip = (place: string) => document.querySelector<HTMLButtonElement>(`[data-place="${place}"]`);

describe("where it shows", () => {
  it("is chips for several places, the New menu among them; none left is a fault", () => {
    const { onSave } = mountEditor();
    expect(chip("new-menu")).not.toBeNull();
    expect(chip("start")?.getAttribute("aria-pressed")).toBe("true");
    chip("new-menu")?.click();
    expect(chip("new-menu")?.getAttribute("aria-pressed")).toBe("true");
    type(text("title"), "Plan");
    type(text("prompt"), "Plan");
    save()?.click();
    expect(onSave).toHaveBeenCalledWith(expect.objectContaining({ places: ["start", "new-menu"] }));
    chip("start")?.click();
    chip("new-menu")?.click();
    save()?.click();
    expect(document.querySelector('[data-field-error="places"]')?.textContent).toBe("Choose where it shows.");
  });
});

describe("the inputs", () => {
  it("adds one, edits its name and type, and refuses a name that is not valid", () => {
    const { onSave } = mountEditor();
    document.querySelector<HTMLButtonElement>('[data-action="input-add"]')?.click();
    expect(document.querySelector('[data-input-row="input1"]')).not.toBeNull();
    const name = document.querySelector<HTMLInputElement>('[data-input-field="name"]');
    type(name, "ticket");
    expect(document.querySelector('[data-input-row="ticket"]')).not.toBeNull();
    // The form keeps its field while the name is typed: it is not drawn again.
    expect(document.querySelector('[data-input-field="name"]')).toBe(name);
    const kind = document.querySelector<HTMLSelectElement>('select[data-input-field="type"]');
    if (kind) kind.value = "choice";
    kind?.dispatchEvent(new Event("change", { bubbles: true }));
    expect(document.querySelector('[data-input-field="choices"]')).not.toBeNull();
    type(document.querySelector<HTMLTextAreaElement>('[data-input-field="choices"]'), "quick\nfull\n");
    type(text("title"), "Plan");
    type(text("prompt"), "Plan {{ input.ticket }}");
    save()?.click();
    expect(onSave).toHaveBeenCalledWith(expect.objectContaining({ inputs: [{ name: "ticket", type: "choice", choices: ["quick", "full"] }] }));
    type(document.querySelector<HTMLInputElement>('[data-input-field="name"]'), "1x");
    expect(document.querySelector('[data-field-error="inputs"]')?.textContent).toContain("1x");
    document.querySelector<HTMLButtonElement>('[data-action="input-delete"]')?.click();
    expect(document.querySelector('[data-part="inputs"] table')).toBeNull();
  });
});

describe("the template's error", () => {
  it("shows the core's line, turns Save and Test start off until the text changes", () => {
    const { onSave, setError } = mountEditor(ownPreset());
    save()?.click();
    expect(onSave).toHaveBeenCalledTimes(1);
    setError("the template failed, line 2: unexpected end of template");
    const panel = () => document.querySelector('[data-part="template-error"]');
    expect(panel()?.textContent).toContain("Template error, line 2");
    expect(panel()?.textContent).toContain("unexpected end of template");
    expect(save()?.disabled).toBe(true);
    expect(testButton()?.disabled).toBe(true);
    type(text("prompt"), "Hi {{ papote.workspace }}\n{% if a %}");
    expect(panel()).toBeNull();
    expect(save()?.disabled).toBe(false);
  });

  it("goes to the line the error names", () => {
    const { setError } = mountEditor(ownPreset({ prompt: "one\ntwo\nthree" }));
    save()?.click();
    setError("line 3: boom");
    const area = text("prompt") as HTMLTextAreaElement;
    document.querySelector<HTMLButtonElement>('[data-action="prompt-goto"]')?.click();
    expect(area.selectionStart).toBe(8);
    expect(lineStart("one\ntwo\nthree", 3)).toBe(8);
    expect(lineStart("one", 5)).toBe(3);
  });

  it("does not take another failure of a save for the template's", () => {
    const { setError } = mountEditor(ownPreset());
    save()?.click();
    setError("the workspace is locked");
    expect(document.querySelector('[data-part="template-error"]')).toBeNull();
    expect(save()?.disabled).toBe(false);
  });
});

const panel = () => document.querySelector('[data-part="template-error"]');

describe("the live check", () => {
  it("renders the draft after a pause with samples for the names it spells out, and shows no error for a good one", async () => {
    mountEditor();
    type(text("prompt"), "{{ fact.path }} {{ env.USER_NAME }} {{ input.ticket }}");
    await vi.waitFor(() => { expect(h.render).toHaveBeenCalledTimes(1); });
    expect(h.render.mock.calls[0]?.[0]).toMatchObject({
      workspace: "dev",
      draft: { prompt: "{{ fact.path }} {{ env.USER_NAME }} {{ input.ticket }}", places: ["start"] },
      facts: { path: "‹path›", workspace: "dev", plugin: "own" },
      env: { USER_NAME: "‹USER_NAME›" },
    });
    expect(panel()).toBeNull();
  });

  it("shows the template's error and its line as soon as the text is wrong, and turns Save and Test start off", async () => {
    h.render.mockResolvedValue({ status: "failed", line: 2, message: "unexpected end of template" });
    mountEditor(ownPreset());
    type(text("prompt"), "Hi\n{% if a %}");
    await vi.waitFor(() => { expect(panel()?.textContent).toContain("Template error, line 2"); });
    expect(panel()?.textContent).toContain("unexpected end of template");
    expect(save()?.disabled).toBe(true);
    expect(testButton()?.disabled).toBe(true);
    expect(testButton()?.title).toContain("Fix the template");
    h.render.mockResolvedValue({ status: "rendered", text: "ok", env: [], papote: {}, inputs: [] });
    type(text("prompt"), "Hi");
    await vi.waitFor(() => { expect(panel()).toBeNull(); });
    expect(save()?.disabled).toBe(false);
    expect(testButton()?.disabled).toBe(false);
  });

  it("does not take a missing env value for the template's fault, nor a refused request", async () => {
    h.render.mockResolvedValueOnce({ status: "failed", message: "not set", missingEnv: ["A"] });
    mountEditor();
    type(text("prompt"), "{{ env.A }}");
    await vi.waitFor(() => { expect(h.render).toHaveBeenCalledTimes(1); });
    await vi.waitFor(() => { expect(panel()).toBeNull(); });
    h.render.mockRejectedValueOnce(new Error("offline"));
    type(text("prompt"), "{{ env.A }} again");
    await vi.waitFor(() => { expect(h.render).toHaveBeenCalledTimes(2); });
    expect(panel()).toBeNull();
    expect(save()?.disabled).toBe(false);
  });

  it("checks nothing for an empty template or one in the old syntax", async () => {
    vi.useFakeTimers();
    try {
      mountEditor(ownPreset({ syntax: "legacy", prompt: "Hi {workspace}" }));
      type(text("prompt"), "Hi {workspace} {path}");
      await vi.advanceTimersByTimeAsync(CHECK_DELAY_MS * 2);
      expect(h.render).not.toHaveBeenCalled();
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("Test start", () => {
  it("opens on the form as it is, saved or not, in draft mode", () => {
    const { onTest } = mountEditor(ownPreset());
    expect(testButton()?.disabled).toBe(false);
    type(text("title"), "Changed");
    expect(testButton()?.disabled).toBe(false);
    testButton()?.click();
    expect(onTest).toHaveBeenCalledWith(expect.objectContaining({ title: "Changed", prompt: "Hi {{ papote.workspace }}" }), expect.objectContaining({ id: "own.1" }));
  });

  it("works for a preset not saved yet, once it has a name and a template", () => {
    const { onTest } = mountEditor();
    expect(testButton()?.disabled).toBe(true);
    type(text("title"), "Plan");
    type(text("prompt"), "Plan {{ papote.workspace }}");
    expect(testButton()?.disabled).toBe(false);
    testButton()?.click();
    expect(onTest).toHaveBeenCalledWith(expect.objectContaining({ title: "Plan" }), null);
  });

  it("is off for a template in the old syntax, with the reason", () => {
    mountEditor(ownPreset({ syntax: "legacy", prompt: "Hi {workspace}" }));
    expect(testButton()?.disabled).toBe(true);
    expect(testButton()?.title).toContain("old syntax");
  });
});

describe("env variables", () => {
  it("lists the names a template uses, and asks before saving a new secret-looking one", () => {
    const { onSave } = mountEditor(ownPreset());
    type(text("prompt"), "Hi {{ env.GITHUB_USER }} {{ env.API_TOKEN }}");
    expect(document.querySelector('[data-part="env-used"]')?.textContent).toContain("GITHUB_USER, API_TOKEN");
    save()?.click();
    expect(onSave).not.toHaveBeenCalled();
    const ask = document.querySelector('[data-node="preset-secret-env"]');
    expect(ask?.textContent).toContain("API_TOKEN");
    expect(ask?.textContent).not.toContain("GITHUB_USER,");
    [...(ask?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((b) => b.textContent.trim() === "Save anyway")?.click();
    expect(onSave).toHaveBeenCalledTimes(1);
  });

  it("does not ask again for a name the saved prompt already had, and saves a plain name at once", () => {
    const { onSave } = mountEditor(ownPreset({ prompt: "Use {{ env.API_TOKEN }}" }));
    type(text("prompt"), "Use {{ env.API_TOKEN }} and {{ env.GITHUB_USER }}");
    save()?.click();
    expect(onSave).toHaveBeenCalledTimes(1);
  });
});

describe("the Insert menu", () => {
  it("puts a variable, a block or a filter at the cursor", () => {
    mountEditor();
    type(text("prompt"), "ab");
    const area = text("prompt") as HTMLTextAreaElement;
    area.setSelectionRange(1, 1);
    document.querySelector<HTMLButtonElement>('[data-action="prompt-insert"]')?.click();
    document.querySelector<HTMLButtonElement>('[data-insert="papote.branch"]')?.click();
    expect(area.value).toBe("a{{ papote.branch }}b");
    document.querySelector<HTMLButtonElement>('[data-action="prompt-insert"]')?.click();
    expect(document.querySelector('[data-insert="block.for"]')).not.toBeNull();
    expect(document.querySelector('[data-insert="filter.upper"]')).not.toBeNull();
    expect(document.querySelector('[data-insert="fact.workspace"]')).not.toBeNull();
    expect(document.querySelector('[data-insert="env"]')).not.toBeNull();
  });
});

describe("Escape in the editor", () => {
  it("goes back to the list when nothing changed, but not from a select", () => {
    const { onCancel } = mountEditor();
    escape(field("agent"));
    expect(onCancel).not.toHaveBeenCalled();
    escape(field("title"));
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(discard()?.hasAttribute("open") ?? false).toBe(false);
  });

  it("asks before discarding changes, and Keep editing keeps them", () => {
    const { onCancel } = mountEditor();
    type(text("title"), "Half done");
    escape(field("title"));
    expect(discard()?.hasAttribute("open")).toBe(true);
    expect(discard()?.textContent).toContain("Discard your changes?");
    answer("Keep editing")?.click();
    expect(onCancel).not.toHaveBeenCalled();
    expect(text("title")?.value).toBe("Half done");
    escape(field("title"));
    answer("Discard")?.click();
    expect(onCancel).toHaveBeenCalledTimes(1);
  });
});

describe("Cancel and the crumb in the editor", () => {
  it("lend the frame's crumb the editor's title and a way back that asks before discarding, until it closes", () => {
    const { onCancel } = mountEditor();
    expect(subPlace()?.here).toBe("New prepared conversation");
    expect(subPlace()?.action).toBe("preset-back");
    subPlace()?.back();
    expect(onCancel).toHaveBeenCalledTimes(1);
    type(text("title"), "Half done");
    subPlace()?.back();
    expect(discard()?.hasAttribute("open")).toBe(true);
    answer("Keep editing")?.click();
    document.querySelector<HTMLButtonElement>('[data-action="preset-cancel"]')?.click();
    expect(discard()?.hasAttribute("open")).toBe(true);
    answer("Discard")?.click();
    expect(onCancel).toHaveBeenCalledTimes(2);
    dispose?.();
    dispose = undefined;
    expect(subPlace()).toBeNull();
  });
});

describe("the setup's selects", () => {
  it("ties a select's error to that select, and only to it", () => {
    const { setOptions } = mountEditor();
    setOptions({ agents: [{ name: "ghost", label: "Ghost" }], providers: [] } as unknown as ChoiceOptions);
    const agent = document.querySelector<HTMLSelectElement>('select[data-field="agent"]');
    if (agent) agent.value = "ghost";
    agent?.dispatchEvent(new Event("change", { bubbles: true }));
    // The workspace's agents change under the form: the agent picked is no longer there.
    setOptions({ agents: [], providers: [] } as unknown as ChoiceOptions);
    expect(agent?.getAttribute("aria-invalid")).toBe("true");
    expect(describedText(agent)).toBe("Agent ghost is not in this workspace.");
    expect(field("provider")?.getAttribute("aria-describedby")).toBeNull();
  });
});
