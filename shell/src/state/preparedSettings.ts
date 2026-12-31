// Settings › Prepared conversations' pure part (wiki: Prepared conversations › The person's
// presets, Settings › Prepared conversations): the list's groups, the places a preset can be
// offered at and the facts each gives, the editor's form, its live checks, and the edits sent to
// `prepared.set`. No store, no socket: tested without a page.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { ChoicePatch } from "@bindings/ChoicePatch";
import type { Effort } from "@bindings/Effort";
import type { MenuPlace } from "@bindings/MenuPlace";
import type { MissingSetup } from "@bindings/MissingSetup";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { PresetChange } from "@bindings/PresetChange";
import type { PresetEdit } from "@bindings/PresetEdit";
import type { PresetInput } from "@bindings/PresetInput";
import type { TemplateSyntax } from "@bindings/TemplateSyntax";
import { CONVERSATION_ITEM_PLACE, addedPlugins, normalizePlace } from "../plugins/contributions";
import { EFFORTS, modelOf, providerOf } from "./pame";
import { MAX_PROMPT_CHARS } from "./prepared";
import { NEW_MENU_PLACE, OWN, placesOfPreset } from "./preparedMenu";
import { MESSAGE_PLACE, START_PLACE, placeName, placeNamesOf, type PlaceNames } from "./preparedSettingsPlaces";
import { pst } from "./preparedSettingsStrings";
import { ALWAYS_FACTS } from "./preparedTemplate";

export { ALWAYS_FACTS, NEW_MENU_PLACE, START_PLACE, placeNamesOf, type PlaceNames };

/** The input names `input.<name>` may take: letters, digits and `_`, not starting with a digit. */
const INPUT_NAME = /^[A-Za-z_][A-Za-z0-9_]*$/;

/** The longest title the backend keeps (`MAX_TITLE_CHARS`). */
export const MAX_TITLE_CHARS = 120;

/** The id of a place's row, which holds its wand switch. */
export function placeRowId(place: string): string {
  return `place:${place}`;
}

/** The icons a preset may pick, the wand first (the shell's set, `Icon.tsx`). */
export const PRESET_ICONS: readonly string[] = [
  "wand", "search", "book-open", "git-branch", "play", "bot", "pencil", "eye", "layout-dashboard", "file-code", "message-square", "wrench",
];

/**
 * The facts a core place gives besides ALWAYS_FACTS, as the backend's reader knows them
 * (`core_facts` in `crates/papote-core/src/plugin/prepared.rs`); null when the shell cannot know
 * them: a pane's item (its view sets the row's facts) or a plugin's own menu place.
 */
export function coreFacts(place: string): string[] | null {
  if (place === START_PLACE || place === NEW_MENU_PLACE) return [];
  if (place === MESSAGE_PLACE) return ["conversation", "message", "role"];
  if (place === CONVERSATION_ITEM_PLACE) return ["conversation", "title", "workPlace", "folder"];
  if (place.startsWith("tab:")) return ["tab"];
  if (place.startsWith("pane:") && place.endsWith("/title")) return ["pane"];
  return null;
}

export interface PlaceOption {
  /** As the shell opens it. */
  place: string;
  /** The place in words (preparedSettingsPlaces.ts). */
  label: string;
  /** The name of the plugin that offers or names it; null for Papote's own. */
  plugin: string | null;
  /** Its facts beyond ALWAYS_FACTS; null when unknown. */
  facts: string[] | null;
}

function coreOption(place: string, names: PlaceNames, offered?: ReadonlyMap<string, string[]>): PlaceOption {
  return { place, label: placeName(place, names), plugin: null, facts: coreFacts(place) ?? offered?.get(place) ?? null };
}

/** The context fields each plugin-offered place gives (`menuPlaces` of the plugins' views), by full place name. */
function offeredFacts(plugins: readonly { menuPlaces?: MenuPlace[] }[]): Map<string, string[]> {
  const out = new Map<string, string[]>();
  for (const p of plugins) for (const m of p.menuPlaces ?? []) if (!out.has(m.place)) out.set(m.place, [...m.context]);
  return out;
}

/**
 * The places a preset of the person's own can be offered at: Papote's (`start`, a message), then
 * those the workspace's plugins name with a `shell.menu` entry or a preset, each once, by plugin.
 * `keep` (an own preset's current places) are listed even when no plugin names them now. A
 * conversation's own menu (`conversation/item`) is none of them: it takes no preset.
 */
export function placesOf(snapshot: PluginsSnapshot | undefined, presets: readonly PreparedPreset[], keep: readonly string[]): PlaceOption[] {
  const names = placeNamesOf(snapshot);
  const out: PlaceOption[] = [coreOption(NEW_MENU_PLACE, names), coreOption(START_PLACE, names), coreOption(MESSAGE_PLACE, names)];
  const plugins = addedPlugins(snapshot);
  const offered = offeredFacts(plugins);
  const seen = new Set(out.map((o) => o.place));
  const push = (place: string, plugin: string | null) => {
    // A conversation's own menu takes no preset (the core refuses one there): never offered.
    if (seen.has(place) || place === CONVERSATION_ITEM_PLACE) return;
    seen.add(place);
    out.push({ ...coreOption(place, names, offered), plugin });
  };
  for (const p of plugins) {
    for (const m of p.menus) push(normalizePlace(p.id, m.place), p.name);
    for (const m of p.menuPlaces ?? []) push(m.place, p.name);
  }
  for (const p of presets) if (p.plugin !== OWN) for (const place of placesOfPreset(p)) push(place, names.plugins.get(p.plugin) ?? p.plugin);
  for (const place of keep) if (place !== "") push(place, null);
  return out;
}

/** A place in words, the plugins' names from `names` (placeNamesOf); the place as written when unknown. */
export function placeLabel(place: string, names?: PlaceNames): string {
  return placeName(place, names);
}

export interface PresetGroup {
  /** OWN, or the plugin's id. */
  key: string;
  presets: PreparedPreset[];
}

/** The person's own first, then each plugin's, in the order `prepared.list` gives them. */
export function groupPresets(presets: readonly PreparedPreset[]): PresetGroup[] {
  const own: PreparedPreset[] = [];
  const byPlugin = new Map<string, PreparedPreset[]>();
  for (const p of presets) {
    if (p.plugin === OWN) {
      own.push(p);
      continue;
    }
    const list = byPlugin.get(p.plugin);
    if (list) list.push(p);
    else byPlugin.set(p.plugin, [p]);
  }
  const groups: PresetGroup[] = own.length > 0 ? [{ key: OWN, presets: own }] : [];
  for (const [key, list] of byPlugin) groups.push({ key, presets: list });
  return groups;
}

/** The list's filter: every preset, the hidden ones, or those of one place. */
export type PresetFilter = { kind: "all" } | { kind: "hidden" } | { kind: "place"; place: string };

export function matchesFilter(preset: PreparedPreset, filter: PresetFilter): boolean {
  if (filter.kind === "all") return true;
  if (filter.kind === "hidden") return preset.hidden;
  return placesOfPreset(preset).includes(filter.place);
}

/** Each place that has a preset, with how many, in order of first appearance. */
export function placeCounts(presets: readonly PreparedPreset[]): { place: string; count: number }[] {
  const counts = new Map<string, number>();
  for (const p of presets) {
    for (const place of new Set(placesOfPreset(p))) counts.set(place, (counts.get(place) ?? 0) + 1);
  }
  return [...counts].map(([place, count]) => ({ place, count }));
}

/** The places the wand switches are listed for: each place with a preset, and each whose wand is hidden. */
export function wandPlaces(presets: readonly PreparedPreset[], wandHidden: readonly string[]): string[] {
  const places = placeCounts(presets).map((p) => p.place);
  for (const place of wandHidden) if (!places.includes(place)) places.push(place);
  return places;
}

/** The line flagging a setup field the workspace lacks. */
export function missingText(m: MissingSetup): string {
  const key = ({ agent: "missing.agent", provider: "missing.provider", model: "missing.model" } as const)[m.field];
  return pst(key, { value: m.value });
}

/* ---------- The editor's form ---------- */

/** The editor's fields; an empty setup field is the workspace's default. */
export interface PresetForm {
  title: string;
  icon: string;
  /** Where it shows, one or more. */
  places: string[];
  prompt: string;
  /** The language of `prompt`: a new or edited own preset is `jinja`; a plugin's still in the old syntax keeps it. */
  syntax: TemplateSyntax;
  inputs: PresetInput[];
  agent: string;
  provider: string;
  model: string;
  /** An Effort, or "" for the default. */
  effort: string;
}

/** The form of a preset, or of a new one at `place`. */
export function formOf(preset: PreparedPreset | null, place = START_PLACE): PresetForm {
  const c = preset?.choice;
  return {
    title: preset?.title ?? "",
    icon: preset?.icon ?? "wand",
    places: preset ? placesOfPreset(preset) : [place],
    prompt: preset?.prompt ?? "",
    syntax: preset?.syntax ?? "jinja",
    inputs: preset ? preset.inputs.map((i) => ({ ...i })) : [],
    agent: c?.agent ?? "",
    provider: c?.provider ?? "",
    model: c?.model ?? "",
    effort: c?.effort ?? "",
  };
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

/** The fault of each input that has one, by its index: a name that is not valid or is taken, a choice with no options. */
export function inputErrors(inputs: readonly PresetInput[]): Map<number, string> {
  const errors = new Map<number, string>();
  const seen = new Set<string>();
  inputs.forEach((input, i) => {
    if (!INPUT_NAME.test(input.name)) errors.set(i, pst("invalid.input.name", { name: input.name }));
    else if (seen.has(input.name)) errors.set(i, pst("invalid.input.dup", { name: input.name }));
    else if (input.type === "choice" && (input.choices ?? []).length === 0) errors.set(i, pst("invalid.input.choices", { name: input.name }));
    seen.add(input.name);
  });
  return errors;
}

/** The form's faults, live: an empty or long title, no place, an empty or long prompt, a bad input, a setup the workspace lacks. */
export function checkForm(form: PresetForm, ctx: CheckContext): FormErrors {
  const errors: FormErrors = {};
  const title = form.title.trim();
  if (title === "") errors.title = pst("invalid.title.empty");
  else if (Array.from(form.title).length > MAX_TITLE_CHARS) errors.title = pst("invalid.title.long", { max: MAX_TITLE_CHARS });
  if (form.places.length === 0) errors.places = pst("invalid.place");
  const prompt = checkPrompt(form.prompt);
  if (prompt !== undefined) errors.prompt = prompt;
  const first = [...inputErrors(form.inputs).values()][0];
  if (first !== undefined) errors.inputs = first;
  const options = ctx.options;
  if (options !== null) {
    const changed = (field: "agent" | "provider" | "model") => form[field] !== "" && form[field] !== ctx.initial[field];
    if (changed("agent") && !options.agents.some((a) => a.name === form.agent)) errors.agent = pst("invalid.agent", { value: form.agent });
    if (changed("provider") && providerOf(options, form.provider) === undefined) errors.provider = pst("invalid.provider", { value: form.provider });
    if (changed("model") && modelOf(options, form.provider, form.model) === undefined) errors.model = pst("invalid.model", { value: form.model });
  }
  return errors;
}

/** The size of the template; its syntax is the core's to check, when the preset is saved or rendered. */
function checkPrompt(prompt: string): string | undefined {
  if (prompt.trim() === "") return pst("invalid.prompt.empty");
  const count = Array.from(prompt).length;
  return count > MAX_PROMPT_CHARS ? pst("invalid.prompt.long", { max: MAX_PROMPT_CHARS, count }) : undefined;
}

/** Whether the form differs from the one it was opened with (its places, inputs and fields). */
export function formChanged(form: PresetForm, initial: PresetForm): boolean {
  return JSON.stringify(form) !== JSON.stringify(initial);
}

/* ---------- What `prepared.set` gets ---------- */

/** The person's whole state of a preset as a change: what an own preset is, what a plugin's is narrowed from. */
function changeOf(preset: PreparedPreset): PresetChange {
  const change: PresetChange = { title: preset.title, prompt: preset.prompt, syntax: preset.syntax, inputs: preset.inputs, hidden: preset.hidden };
  if (preset.icon !== undefined) change.icon = preset.icon;
  if (preset.choice !== undefined) change.choice = preset.choice;
  if (preset.order !== undefined) change.order = preset.order;
  if (preset.plugin === OWN) change.places = preset.places;
  return change;
}

/**
 * The edit that saves `form`: a new own preset (no id), an own one replaced whole, or a plugin's
 * with every field (the backend keeps those that differ from what the plugin ships). Hidden and
 * order are kept as they are. A plugin preset's setup cleared to nothing is `{}`, the workspace's
 * defaults, only when it had one; else it is left out.
 */
export function editOf(preset: PreparedPreset | null, form: PresetForm): PresetEdit {
  const choice = choiceOf(form);
  const base: PresetChange = preset ? changeOf(preset) : { hidden: false };
  const change: PresetChange = { ...base, title: form.title.trim(), prompt: form.prompt, syntax: form.syntax, inputs: form.inputs };
  if (form.icon === "wand") delete change.icon;
  else change.icon = form.icon;
  if (Object.keys(choice).length > 0 || preset?.choice !== undefined) change.choice = choice;
  else delete change.choice;
  if (preset === null || preset.plugin === OWN) change.places = form.places;
  if (change.hidden === false) delete change.hidden;
  return preset === null ? { preset: change } : { id: preset.id, preset: change };
}

/** The edit that adds a first example of the person's own: it asks for a ticket and opens from the New menu. */
export function exampleEdit(): PresetEdit {
  return {
    preset: {
      title: pst("example.title"),
      places: [NEW_MENU_PLACE],
      inputs: [{ name: "ticket", label: pst("example.label"), type: "text", required: true }],
      prompt: pst("example.prompt"),
      syntax: "jinja",
    },
  };
}

/** The edit that shows or hides a preset, its other fields as they are. */
export function hiddenEdit(preset: PreparedPreset, hidden: boolean): PresetEdit {
  const change = changeOf(preset);
  if (hidden) change.hidden = true;
  else delete change.hidden;
  return { id: preset.id, preset: change };
}

/** The edit of a place's wand switch: off keeps a row, on removes it. */
export function wandEdit(place: string, shown: boolean): PresetEdit {
  return { id: placeRowId(place), preset: shown ? {} : { wandHidden: true } };
}
