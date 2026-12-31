// The editor's input variables (wiki: Prepared conversations › What changes in a preset): each
// input as the form holds it, to and from the wire's `PresetInput`, and checked live with the
// core's rules (`crates/papote-core/src/presets/inputs.rs`), each fault under its field. Pure.

import type { InputKind } from "@bindings/InputKind";
import type { PresetInput } from "@bindings/PresetInput";
import { fileFaultText, filePathFault } from "./preparedRefs";
import { pst } from "./preparedSettingsStrings";

/** Most inputs one preset declares (`MAX_INPUTS`). */
export const MAX_INPUTS = 20;
/** Most choices of a `choice` input (`MAX_CHOICES`). */
export const MAX_CHOICES = 50;
/** The longest input name and label (`MAX_INPUT_NAME_CHARS`). */
export const MAX_INPUT_NAME_CHARS = 64;
/** The longest text value: a default, a choice (`MAX_INPUT_VALUE_CHARS`). */
export const MAX_INPUT_VALUE_CHARS = 10_000;
/** Most items of a list default (`MAX_LIST_ITEMS`). */
export const MAX_LIST_ITEMS = 200;

/** The kinds, in the order the editor offers them. */
export const INPUT_KINDS: readonly InputKind[] = ["text", "multi", "choice", "bool", "list", "file", "conversation"];

/** Whether a kind takes a default: every one but `conversation`, which `prepared.set` refuses one for. */
export function takesDefault(type: InputKind): boolean {
  return type !== "conversation";
}

/** One input as the editor holds it: text fields as typed, turned into a `PresetInput` on save. */
export interface InputForm {
  /** Stable within the editor (a row's identity while its name is typed); never sent. */
  key: string;
  name: string;
  /** "" for none: the dialog shows the name. */
  label: string;
  type: InputKind;
  /** A `choice` input's options, one per line. */
  choices: string;
  /** The default of a text, multi-line or choice input; a list's, one item per line. */
  defaultText: string;
  /** A yes/no input's default. */
  defaultFlag: boolean;
  required: boolean;
}

export type InputField = "name" | "label" | "choices" | "default";
export type InputErrors = Partial<Record<InputField, string>>;

const NAME = /^[A-Za-z_][A-Za-z0-9_]*$/;
const count = (text: string) => Array.from(text).length;

/** Lines of a text area: `\r` dropped, blank lines left out. */
export function linesOf(text: string): string[] {
  return text.split("\n").map((l) => l.replace(/\r$/, "")).filter((l) => l.trim() !== "");
}

let made = 0;
function freshKey(): string {
  made += 1;
  return `in-${made}`;
}

/** The form of a declared input. */
export function inputFormOf(input: PresetInput): InputForm {
  const d = input.default;
  return {
    key: freshKey(),
    name: input.name,
    label: input.label ?? "",
    type: input.type,
    choices: (input.choices ?? []).join("\n"),
    // A conversation takes no default: one a stored input still held would never be sent back.
    defaultText: !takesDefault(input.type) ? "" : typeof d === "string" ? d : Array.isArray(d) ? d.join("\n") : "",
    defaultFlag: d === true,
    required: input.required === true,
  };
}

/** A new text input, named `input<n>` with the first n no other input takes. */
export function newInput(taken: readonly InputForm[]): InputForm {
  let n = taken.length + 1;
  while (taken.some((i) => i.name === `input${n}`)) n += 1;
  return { key: freshKey(), name: `input${n}`, label: "", type: "text", choices: "", defaultText: "", defaultFlag: false, required: false };
}

/** The input with another kind: a one-line default kept as a multi-line or a file one and back, the others cleared. */
export function withKind(input: InputForm, type: InputKind): InputForm {
  const keepText = keepsText(input.type, type);
  return {
    ...input, type, defaultText: keepText ? input.defaultText : "", defaultFlag: false,
    choices: type === "choice" ? input.choices : "",
    // A yes/no is never empty: Required means nothing for it.
    required: type === "bool" ? false : input.required,
  };
}

/** Whether a default typed for `from` still means something as `to`'s: one line of text between text and multi-line or file. */
function keepsText(from: InputKind, to: InputKind): boolean {
  if (from === to) return true;
  const pair = new Set([from, to]);
  return pair.has("text") && (pair.has("multi") || pair.has("file"));
}

/** The wire's input: a blank label left out, choices only on a choice, a default only when set and taken (never a conversation's). */
export function inputOf(form: InputForm): PresetInput {
  const out: PresetInput = { name: form.name, type: form.type };
  if (form.label.trim() !== "") out.label = form.label;
  if (form.type === "choice") out.choices = linesOf(form.choices);
  if (form.type === "bool") {
    if (form.defaultFlag) out.default = true;
  } else if (form.type === "list") {
    const items = linesOf(form.defaultText);
    if (items.length > 0) out.default = items;
  } else if (takesDefault(form.type) && form.defaultText !== "") {
    out.default = form.defaultText;
  }
  if (form.required) out.required = true;
  return out;
}

function nameError(input: InputForm, all: readonly InputForm[]): string | undefined {
  if (!NAME.test(input.name) || count(input.name) > MAX_INPUT_NAME_CHARS) return pst("input.invalid.name", { max: MAX_INPUT_NAME_CHARS });
  if (all.some((o) => o.key !== input.key && o.name === input.name)) return pst("input.invalid.twice", { name: input.name });
  return undefined;
}

function choicesError(input: InputForm): string | undefined {
  if (input.type !== "choice") return undefined;
  const choices = linesOf(input.choices);
  if (choices.length === 0 || choices.length > MAX_CHOICES) return pst("input.invalid.choices", { max: MAX_CHOICES });
  if (choices.some((c) => count(c) > MAX_INPUT_VALUE_CHARS)) return pst("input.invalid.choiceLong", { max: MAX_INPUT_VALUE_CHARS });
  const twice = choices.find((c, i) => choices.indexOf(c) !== i);
  return twice === undefined ? undefined : pst("input.invalid.choiceTwice", { choice: twice });
}

function defaultError(input: InputForm): string | undefined {
  if (input.type === "bool" || !takesDefault(input.type)) return undefined;
  if (input.type === "list") {
    const items = linesOf(input.defaultText);
    return items.length > MAX_LIST_ITEMS ? pst("input.invalid.listLong", { max: MAX_LIST_ITEMS }) : undefined;
  }
  if (count(input.defaultText) > MAX_INPUT_VALUE_CHARS) return pst("input.invalid.defaultLong", { max: MAX_INPUT_VALUE_CHARS });
  if (input.type === "choice" && input.defaultText !== "" && !linesOf(input.choices).includes(input.defaultText)) return pst("input.invalid.defaultChoice");
  const fault = input.type === "file" ? filePathFault(input.defaultText) : null;
  return fault === null ? undefined : fileFaultText(fault);
}

/** One input's faults, against the others for its name. */
export function checkInput(input: InputForm, all: readonly InputForm[]): InputErrors {
  const errors: InputErrors = {};
  const name = nameError(input, all);
  if (name !== undefined) errors.name = name;
  if (count(input.label) > MAX_INPUT_NAME_CHARS) errors.label = pst("input.invalid.label", { max: MAX_INPUT_NAME_CHARS });
  const choices = choicesError(input);
  if (choices !== undefined) errors.choices = choices;
  const def = defaultError(input);
  if (def !== undefined) errors.default = def;
  return errors;
}

/** Every input's faults, by key; only those at fault are listed. */
export function checkInputs(inputs: readonly InputForm[]): Record<string, InputErrors> {
  const out: Record<string, InputErrors> = {};
  for (const input of inputs) {
    const errors = checkInput(input, inputs);
    if (Object.keys(errors).length > 0) out[input.key] = errors;
  }
  return out;
}

/** The kind in words, as the editor's type control and table name it. */
export function kindLabel(type: InputKind): string {
  return pst(`input.type.${type}` as const);
}

/** What a kind gives the dialog and the template, in a sentence. */
export function kindHint(type: InputKind): string {
  return pst(`input.hint.${type}` as const);
}

/** The default as the inputs' table says it: "—" for none, "Yes"/"No", a list's item count. */
export function defaultSummary(input: InputForm): string {
  if (input.type === "bool") return pst(input.defaultFlag ? "input.default.yes" : "input.default.no");
  if (input.type === "list") {
    const items = linesOf(input.defaultText);
    return items.length === 0 ? pst("input.default.none") : items.join(", ");
  }
  return input.defaultText === "" ? pst("input.default.none") : input.defaultText;
}
