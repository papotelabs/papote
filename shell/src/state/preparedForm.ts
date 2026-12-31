// The prepared conversation editor's form (wiki: Prepared conversations › Screens › 3): its fields,
// their live checks (the template itself is the core's `prepared.check`, preparedCheck.ts), what
// `prepared.check`, Test start and `prepared.set` get from it, the facts its places share, and the
// env names a save asks about. Pure: tested without a page.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { Effort } from "@bindings/Effort";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { PresetChange } from "@bindings/PresetChange";
import type { PresetEdit } from "@bindings/PresetEdit";
import type { PlaceNeeds } from "@bindings/PlaceNeeds";
import type { TemplateSyntax } from "@bindings/TemplateSyntax";
import type { TemplateUses } from "@bindings/TemplateUses";
import { EFFORTS, modelOf, providerOf } from "./pame";
import { inputFormOf, inputOf, type InputForm } from "./preparedInputs";
import { OWN } from "./preparedMenu";
import { ALWAYS_FACTS, START_PLACE, changeOf, placesOfPreset, type PlaceOption } from "./preparedSettings";
import { pst } from "./preparedSettingsStrings";

/** The longest title the core keeps (`MAX_TITLE_CHARS`). */
export const MAX_TITLE_CHARS = 120;
/** The longest template, in characters (`MAX_PROMPT_CHARS`). */
export const MAX_TEMPLATE_CHARS = 10_000;
/** Most places one preset shows at. */
export const MAX_PLACES = 8;

/** The icons a preset may pick, the wand first (the shell's set, `Icon.tsx`). */
export const PRESET_ICONS: readonly string[] = [
  "wand", "search", "book-open", "git-branch", "play", "bot", "pencil", "eye", "layout-dashboard", "file-code", "message-square", "wrench",
];

/** The editor's fields; an empty setup field is the workspace's default. */
export interface PresetForm {
  title: string;
  icon: string;
  /** Where it shows, in the order chosen: one to MAX_PLACES. A plugin's are its manifest's. */
  places: string[];
  prompt: string;
  agent: string;
  provider: string;
  model: string;
  /** An Effort, or "" for the default. */
  effort: string;
  inputs: InputForm[];
}

/** The form of a preset, or of a new one at `places`. */
export function formOf(preset: PreparedPreset | null, places: readonly string[] = [START_PLACE]): PresetForm {
  const c = preset?.choice;
  return {
    title: preset?.title ?? "",
    icon: preset?.icon ?? "wand",
    places: preset ? placesOfPreset(preset) : [...places],
    prompt: preset?.prompt ?? "",
    agent: c?.agent ?? "",
    provider: c?.provider ?? "",
    model: c?.model ?? "",
    effort: c?.effort ?? "",
    inputs: (preset?.inputs ?? []).map(inputFormOf),
  };
}

/** What a form holds, for "was it changed": its inputs as the wire has them (their keys are the editor's). */
export function formKey(form: PresetForm): string {
  const { inputs, ...rest } = form;
  return JSON.stringify({ ...rest, inputs: inputs.map(inputOf) });
}

function effortOf(value: string): Effort | undefined {
  return EFFORTS.find((e) => e === value);
}

/** The setup the form names: the fields it sets, the others left to the workspace. */
export function choiceOf(form: PresetForm): ChoicePatch {
  const choice: ChoicePatch = {};
  if (form.agent !== "") choice.agent = form.agent;
  if (form.provider !== "") choice.provider = form.provider;
  if (form.provider !== "" && form.model !== "") choice.model = form.model;
  const effort = effortOf(form.effort);
  if (effort !== undefined) choice.effort = effort;
  return choice;
}

/** The provider changed: its model is kept only when the new provider offers it. */
export function withProvider(form: PresetForm, provider: string, options: ChoiceOptions | null): PresetForm {
  const keepModel = provider !== "" && form.model !== "" && (options === null || modelOf(options, provider, form.model) !== undefined);
  return { ...form, provider, model: keepModel ? form.model : "" };
}

export type FormField = "title" | "places" | "prompt" | "inputs" | "agent" | "provider" | "model";
export type FormErrors = Partial<Record<FormField, string>>;

export interface CheckContext {
  /** The workspace's options; null when not known (the setup is not checked). */
  options: ChoiceOptions | null;
  /** The form as it was opened: a setup value kept as saved is not refused (the row is flagged instead). */
  initial: PresetForm;
}

/** The form's faults the shell can tell, live: the template's own are the core's (preparedCheck.ts). */
export function checkForm(form: PresetForm, ctx: CheckContext): FormErrors {
  const errors: FormErrors = {};
  const title = form.title.trim();
  if (title === "") errors.title = pst("invalid.title.empty");
  else if (Array.from(form.title).length > MAX_TITLE_CHARS) errors.title = pst("invalid.title.long", { max: MAX_TITLE_CHARS });
  if (form.places.length === 0) errors.places = pst("invalid.place");
  else if (form.places.length > MAX_PLACES) errors.places = pst("invalid.place.many", { max: MAX_PLACES });
  const prompt = promptError(form.prompt);
  if (prompt !== undefined) errors.prompt = prompt;
  const options = ctx.options;
  if (options !== null) {
    const changed = (field: "agent" | "provider" | "model") => form[field] !== "" && form[field] !== ctx.initial[field];
    if (changed("agent") && !options.agents.some((a) => a.name === form.agent)) errors.agent = pst("invalid.agent", { value: form.agent });
    if (changed("provider") && providerOf(options, form.provider) === undefined) errors.provider = pst("invalid.provider", { value: form.provider });
    if (changed("model") && modelOf(options, form.provider, form.model) === undefined) errors.model = pst("invalid.model", { value: form.model });
  }
  return errors;
}

/** An empty or too long template; undefined when the core may check it. */
export function promptError(prompt: string): string | undefined {
  if (prompt.trim() === "") return pst("invalid.prompt.empty");
  const count = Array.from(prompt).length;
  return count > MAX_TEMPLATE_CHARS ? pst("invalid.prompt.long", { max: MAX_TEMPLATE_CHARS, count }) : undefined;
}

/** The syntax a save writes: Jinja, unless a legacy template the core could not convert is kept as it was. */
function syntaxOf(preset: PreparedPreset | null, form: PresetForm): TemplateSyntax {
  return preset?.syntax === "legacy" && form.prompt === preset.prompt ? "legacy" : "jinja";
}

/** Whether the form's places are its own to send: a plugin's preset keeps its manifest's. */
const ownPlaces = (preset: PreparedPreset | null) => preset === null || preset.plugin === OWN;

/**
 * The form as `prepared.set`, `prepared.check` and Test start take it: a new own preset whole, an
 * own one replaced whole, or a plugin's with every field (the core keeps those that differ from what
 * the plugin ships), never its places. Hidden and order are kept as they are. A plugin preset's
 * setup cleared to nothing is `{}`, the workspace's defaults, only when it had one; else left out.
 */
export function draftOf(preset: PreparedPreset | null, form: PresetForm): PresetChange {
  const choice = choiceOf(form);
  const base: PresetChange = preset ? changeOf(preset) : { hidden: false };
  const change: PresetChange = { ...base, title: form.title.trim(), prompt: form.prompt, syntax: syntaxOf(preset, form), inputs: form.inputs.map(inputOf) };
  if (form.icon === "wand") delete change.icon;
  else change.icon = form.icon;
  if (Object.keys(choice).length > 0 || preset?.choice !== undefined) change.choice = choice;
  else delete change.choice;
  if (ownPlaces(preset)) change.places = [...form.places];
  else delete change.places;
  delete change.place;
  if (change.hidden === false) delete change.hidden;
  return change;
}

/** The edit that saves `form`. */
export function editOf(preset: PreparedPreset | null, form: PresetForm): PresetEdit {
  const change = draftOf(preset, form);
  return preset === null ? { preset: change } : { id: preset.id, preset: change };
}

/** What the template check depends on: a change of the title or the setup does not ask again. */
export function checkKey(preset: PreparedPreset | null, form: PresetForm): string {
  return JSON.stringify({ prompt: form.prompt, syntax: syntaxOf(preset, form), places: ownPlaces(preset) ? form.places : null, inputs: form.inputs.map(inputOf) });
}

/** The facts the chosen places give: those every one gives, those only some give (and which), and the places whose facts are unknown. */
export interface SharedFacts {
  common: string[];
  partial: { fact: string; places: PlaceOption[] }[];
  unknown: PlaceOption[];
}

export function sharedFacts(places: readonly PlaceOption[]): SharedFacts {
  const known = places.filter((p) => p.facts !== null);
  const unknown = places.filter((p) => p.facts === null);
  const all = new Set<string>();
  for (const p of known) for (const f of p.facts ?? []) all.add(f);
  const common = [...ALWAYS_FACTS];
  const partial: SharedFacts["partial"] = [];
  for (const fact of all) {
    const at = known.filter((p) => p.facts?.includes(fact) === true);
    if (at.length === known.length && unknown.length === 0) common.push(fact);
    else partial.push({ fact, places: at });
  }
  return { common, partial, unknown };
}

/** Sample facts for Test start at `place`: each fact it gives (or, unknown, each the template names) as `‹name›`; the core adds `workspace` and `plugin`. */
export function sampleFacts(place: PlaceOption | undefined, named: readonly string[]): Record<string, string> {
  // A Map, then own properties: `fact.constructor` is not "in" it, and `__proto__` becomes a fact, not the prototype.
  const facts = new Map<string, string>();
  for (const name of place?.facts ?? named) if (!ALWAYS_FACTS.includes(name)) facts.set(name, `‹${name}›`);
  return Object.fromEntries(facts);
}

/**
 * The preset Test start shows (preparedDialog.ts): the stored one, or a new own one (`id` ""), with
 * the form's title, places, setup and inputs and what the check found; the dialog renders the
 * `draft` itself, never this prompt.
 */
export function draftPresetOf(preset: PreparedPreset | null, form: PresetForm, checked: { uses: TemplateUses; needs: PlaceNeeds[] }): PreparedPreset {
  const base: PreparedPreset = preset ?? {
    id: "", plugin: OWN, place: "", places: [], title: "", prompt: "", syntax: "jinja", inputs: [], needsDialog: true, needs: [], uses: checked.uses,
    priority: 0, hidden: false, edited: false, missing: [],
  };
  const choice = choiceOf(form);
  const out: PreparedPreset = {
    ...base,
    uses: checked.uses,
    title: form.title.trim(),
    icon: form.icon,
    places: [...form.places],
    place: form.places[0] ?? base.place,
    prompt: form.prompt,
    inputs: form.inputs.map(inputOf),
    needsDialog: true,
    needs: checked.needs,
  };
  if (Object.keys(choice).length > 0) out.choice = choice;
  else delete out.choice;
  return out;
}

const SECRET = /TOKEN|KEY|SECRET|PASSWORD/i;

/** The env names that look like secrets (TOKEN, KEY, SECRET, PASSWORD, any case). */
export function secretNames(env: readonly string[]): string[] {
  return env.filter((n) => SECRET.test(n));
}

/**
 * The secret-looking names a save asks about: none when every one was already in the saved preset
 * (confirmed when it was saved), else all of them.
 */
export function secretsToConfirm(env: readonly string[], saved: readonly string[]): string[] {
  const now = secretNames(env);
  return now.every((n) => saved.includes(n)) ? [] : now;
}
