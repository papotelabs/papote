// @vitest-environment jsdom
// Settings › Prepared conversations › the editor, drawn: Save with faults shows each error under
// its field, tied to it, and focuses the first; Escape goes back to the list when nothing changed,
// asks before discarding changes, and leaves a select's Escape alone; so do Cancel and the frame's
// crumb, which ends with the editor's title while it is open; a setup select's error is tied to
// that select.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { Workspace } from "@bindings/Workspace";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { formOf, placesOf, type PresetForm } from "../src/state/preparedSettings";
import { PreparedEditor } from "../src/ui/settings/PreparedEditor";
import { subPlace } from "../src/ui/settings/SettingsCrumbs";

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
});

function mountEditor() {
  const onSave = vi.fn<(form: PresetForm) => void>();
  const onCancel = vi.fn();
  const [options, setOptions] = createSignal<ChoiceOptions | null>(null);
  const host = document.createElement("div");
  document.body.append(host);
  const workspace = { slug: "dev", name: "Dev" } as unknown as Workspace;
  dispose = render(() => createComponent(PreparedEditor, {
    preset: null, workspace, places: placesOf(undefined, [], null), pluginName: null, get options() { return options(); }, optionsError: null,
    busy: false, error: null, onSave, onReset: () => undefined, onCancel,
  }), host);
  return { host, onSave, onCancel, setOptions };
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
    type(text("prompt"), "Plan {workspace}");
    document.querySelector<HTMLButtonElement>('[data-action="preset-save"]')?.click();
    expect(onSave).toHaveBeenCalledWith({ ...formOf(null), title: "Plan", prompt: "Plan {workspace}" });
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
