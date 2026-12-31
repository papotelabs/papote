// Mounts Settings › Prepared conversations' editor for the drawn tests, with the core's
// `prepared.check` answered by the test, and the DOM helpers they share.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { Workspace } from "@bindings/Workspace";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { vi } from "vitest";
import type { PreparedCheckParams, PreparedCheckResult } from "../src/api/preparedWire";
import type { PresetForm } from "../src/state/preparedForm";
import { placesOf, type PlaceOption } from "../src/state/preparedSettings";
import { PreparedEditor } from "../src/ui/settings/PreparedEditor";

let disposeNow: (() => void) | undefined;

/** Stubs what jsdom lacks; call in `beforeAll`. */
export function stubPage(): void {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  Element.prototype.scrollIntoView = function scrollIntoView() { /* jsdom draws nothing */ };
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
}

/** Unmounts the editor; call in `afterEach`. */
export function unmount(): void {
  disposeNow?.();
  disposeNow = undefined;
  document.body.innerHTML = "";
}

export const validCheck = (over: Partial<Extract<PreparedCheckResult, { status: "valid" }>> = {}): PreparedCheckResult => ({
  status: "valid", uses: { env: [], papote: [], fact: [], input: [] }, needsDialog: false, needs: [], ...over,
});

export function mountEditor(opts: {
  preset?: PreparedPreset | null;
  initial?: PresetForm;
  check?: (params: PreparedCheckParams) => Promise<PreparedCheckResult>;
  /** The places offered; those of no plugin when absent. */
  places?: PlaceOption[];
} = {}) {
  const onSave = vi.fn<(form: PresetForm) => void>();
  const onCancel = vi.fn();
  const check = vi.fn(opts.check ?? (() => Promise.resolve(validCheck())));
  const [options, setOptions] = createSignal<ChoiceOptions | null>(null);
  const host = document.createElement("div");
  document.body.append(host);
  const workspace = { slug: "dev", name: "Dev" } as unknown as Workspace;
  const preset = opts.preset ?? null;
  disposeNow = render(() => createComponent(PreparedEditor, {
    preset, initial: opts.initial, workspace, places: opts.places ?? placesOf(undefined, preset ? [preset] : [], preset?.plugin === "own" ? preset.places : []), pluginName: preset ? "Files" : null,
    get options() { return options(); }, optionsError: null, busy: false, error: null, check, onSave, onReset: () => undefined, onCancel,
  }), host);
  return { host, onSave, onCancel, check, setOptions };
}

export const field = (name: string) => document.querySelector<HTMLElement>(`[data-field="${name}"]`);
export const text = (name: string) => document.querySelector<HTMLInputElement | HTMLTextAreaElement>(`[data-field="${name}"]`);
export const action = (name: string) => document.querySelector<HTMLButtonElement>(`[data-action="${name}"]`);
export const describedText = (el: Element | null) =>
  (el?.getAttribute("aria-describedby") ?? "").split(" ").map((id) => document.getElementById(id)?.textContent ?? "").join(" ").trim();
export const escape = (on: Element | null) => { on?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); };
export function type(el: HTMLInputElement | HTMLTextAreaElement | null, value: string): void {
  if (!el) return;
  el.value = value;
  el.dispatchEvent(new InputEvent("input", { bubbles: true }));
}
export const dialog = (node: string) => document.querySelector(`[data-node="${node}"]`);
export const answer = (node: string, label: string) =>
  [...(dialog(node)?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((b) => b.textContent.trim() === label);
/** Whether Save is on: the current template was checked valid. */
export const saveOn = () => action("preset-save")?.disabled === false;
