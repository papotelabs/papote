// The editor's draft (wiki: Prepared conversations › Screens › 3, 3b): what `prepared.render` takes
// to check and to test a template that is not saved yet, and the live check that asks it, after a
// pause, each time the draft changes. The check fills every name the template spells out with a
// sample, so only the template's own faults (syntax, a filter, an unknown block) come back as
// errors; a missing env value or fact is the Start dialog's to show.

import type { PreparedDraft } from "@bindings/PreparedDraft";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { PreparedRenderResult } from "@bindings/PreparedRenderResult";
import type { PreparedRunParams } from "@bindings/PreparedRunParams";
import { createEffect, createSignal, on, onCleanup, type Accessor } from "solid-js";
import { initialValues, wireInputs } from "./preparedInputs";
import { OWN } from "./preparedMenu";
import { choiceOf, type PresetForm } from "./preparedSettings";
import { envNamesOf, errorLineOf, factNamesOf, type TemplateFault } from "./preparedTemplate";

/** The pause between the last keystroke and the check it asks for. */
export const CHECK_DELAY_MS = 400;

/** The sample put where a value is not known yet. */
const sample = (name: string) => `‹${name}›`;

/** The places the draft is offered at: the form's own, or a plugin's as its manifest lists them. */
export function draftPlaces(form: PresetForm, preset: PreparedPreset | null): string[] {
  return preset !== null && preset.plugin !== OWN ? [...preset.places] : [...form.places];
}

/** The draft the core renders: the form's template, inputs and places. */
export function draftOf(form: PresetForm, preset: PreparedPreset | null): PreparedDraft {
  return { prompt: form.prompt, inputs: form.inputs, places: draftPlaces(form, preset) };
}

/** The params of a live check of `form`: samples for the facts, env and inputs the template names. */
export function checkParams(workspace: string, form: PresetForm, preset: PreparedPreset | null): PreparedRunParams {
  const draft = draftOf(form, preset);
  const values = initialValues(form.inputs);
  const inputs = wireInputs(form.inputs, values);
  for (const input of form.inputs) {
    if (input.required === true && input.type !== "bool" && (values[input.name] ?? "") === "") {
      inputs[input.name] = input.type === "list" ? [sample(input.name)] : sample(input.name);
    }
  }
  const facts: Record<string, string> = { workspace, plugin: preset?.plugin ?? OWN };
  for (const name of factNamesOf(form.prompt)) facts[name] ??= sample(name);
  const env = Object.fromEntries(envNamesOf(form.prompt).map((name) => [name, sample(name)]));
  return { workspace, draft, place: draft.places[0] ?? "", facts, inputs, env };
}

/** The preset the Start dialog shows for a draft of `form`: its name, setup and inputs; no id, nothing saved. */
export function draftPreset(form: PresetForm, preset: PreparedPreset | null): PreparedPreset {
  return {
    id: preset?.id ?? "own.0",
    plugin: preset?.plugin ?? OWN,
    place: draftPlaces(form, preset)[0] ?? "",
    places: draftPlaces(form, preset),
    title: form.title.trim() === "" ? sample("draft") : form.title.trim(),
    prompt: form.prompt,
    syntax: form.syntax,
    inputs: form.inputs,
    needsDialog: true,
    needs: [],
    choice: choiceOf(form),
    priority: 0,
    hidden: false,
    edited: false,
    missing: [],
  };
}

/** What the core said of a draft: a fault with its line when the render failed on the template, else null. */
export function faultOf(answer: PreparedRenderResult): TemplateFault | null {
  if (answer.status !== "failed") return null;
  // A missing env value is no fault of the template: the dialog shows it.
  if ((answer.missingEnv?.length ?? 0) > 0) return null;
  return { line: answer.line ?? errorLineOf(answer.message), message: answer.message };
}

/** The live check of the editor: the template's fault, or null when it renders (or is not checked). */
export interface DraftCheck {
  fault: Accessor<TemplateFault | null>;
  /** A check is due or on its way. */
  checking: Accessor<boolean>;
}

/**
 * Checks the draft `params()` makes, after `delay`, each time it changes; `params()` null (nothing
 * to check: a template in the old syntax) clears the fault. An answer that is no longer the latest
 * is dropped. A refused request (the socket) is no fault of the template. Call inside a component.
 */
export function createDraftCheck(
  params: Accessor<PreparedRunParams | null>,
  render: (params: PreparedRunParams) => Promise<PreparedRenderResult>,
  delay: number = CHECK_DELAY_MS,
): DraftCheck {
  const [fault, setFault] = createSignal<TemplateFault | null>(null);
  const [checking, setChecking] = createSignal(false);
  let asked = 0;
  createEffect(on(params, (next) => {
    const mine = ++asked;
    if (next === null) {
      setFault(null);
      setChecking(false);
      return;
    }
    setChecking(true);
    const timer = setTimeout(() => {
      render(next).then((answer) => {
        if (mine !== asked) return;
        setFault(faultOf(answer));
        setChecking(false);
      }, () => {
        if (mine !== asked) return;
        setFault(null);
        setChecking(false);
      });
    }, delay);
    onCleanup(() => { clearTimeout(timer); });
  }));
  onCleanup(() => { asked += 1; });
  return { fault, checking };
}
