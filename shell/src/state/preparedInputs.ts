// The values of a preset's inputs in the Start dialog (wiki: Prepared conversations › What changes
// in a preset): the form's starting values from the defaults, which of them still block Start, and
// the shape the core takes (`prepared.render`'s `inputs`). Pure: no store, no socket.

import type { InputDefault } from "@bindings/InputDefault";
import type { PresetInput } from "@bindings/PresetInput";

/** What the dialog holds for one input: text for every kind but yes/no; a list is its text, one item per line. */
export type InputValues = Record<string, string | boolean>;

/** The items of a list input's text: one a line, blank lines dropped. */
export function listFromText(text: string): string[] {
  return text.split(/\r?\n/).map((line) => line.trim()).filter((line) => line !== "");
}

/** A default as the dialog holds it. */
function heldDefault(input: PresetInput): string | boolean {
  const value: InputDefault | undefined = input.default;
  if (input.type === "bool") return value === true;
  if (Array.isArray(value)) return value.join("\n");
  return typeof value === "string" ? value : "";
}

/** The starting values of the form: each input at its default, else empty. */
export function initialValues(inputs: readonly PresetInput[]): InputValues {
  const values: InputValues = {};
  for (const input of inputs) values[input.name] = heldDefault(input);
  return values;
}

/** What the core takes for each input: a string, a boolean, or a list of strings. */
export function wireInputs(inputs: readonly PresetInput[], values: InputValues): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const input of inputs) {
    const value = values[input.name] ?? heldDefault(input);
    if (input.type === "bool") out[input.name] = value === true;
    else if (input.type === "list") out[input.name] = listFromText(typeof value === "string" ? value : "");
    else out[input.name] = typeof value === "string" ? value : "";
  }
  return out;
}

/** The names of the required inputs that hold nothing (a yes/no is never empty). */
export function emptyRequired(inputs: readonly PresetInput[], values: InputValues): string[] {
  return inputs
    .filter((input) => {
      if (input.required !== true || input.type === "bool") return false;
      const value = values[input.name];
      const text = typeof value === "string" ? value : "";
      return input.type === "list" ? listFromText(text).length === 0 : text.trim() === "";
    })
    .map((input) => input.name);
}

/** An input's label: its own, else its name. */
export function inputLabel(input: PresetInput): string {
  return input.label !== undefined && input.label.trim() !== "" ? input.label : input.name;
}
