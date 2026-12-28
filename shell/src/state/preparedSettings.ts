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
import { CONVERSATION_ITEM_PLACE, addedPlugins, normalizePlace } from "../plugins/contributions";
import { EFFORTS, modelOf, providerOf } from "./pame";
import { MAX_PROMPT_CHARS, placeholdersOf } from "./prepared";
import { OWN, placeOfPreset } from "./preparedMenu";
import { MESSAGE_PLACE, START_PLACE, placeName, placeNamesOf, type PlaceNames } from "./preparedSettingsPlaces";
import { pst } from "./preparedSettingsStrings";

export { START_PLACE, placeNamesOf, type PlaceNames };

/** The facts every place gives, the shell adding them (wiki: Placeholders). */
export const ALWAYS_FACTS: readonly string[] = ["workspace", "plugin"];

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
  if (place === START_PLACE) return [];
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
 * `keep` (an own preset's current place) is listed even when no plugin names it now. A
 * conversation's own menu (`conversation/item`) is none of them: it takes no preset.
 */
export function placesOf(snapshot: PluginsSnapshot | undefined, presets: readonly PreparedPreset[], keep: string | null): PlaceOption[] {
  const names = placeNamesOf(snapshot);
  const out: PlaceOption[] = [coreOption(START_PLACE, names), coreOption(MESSAGE_PLACE, names)];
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
  for (const p of presets) if (p.plugin !== OWN) push(placeOfPreset(p), names.plugins.get(p.plugin) ?? p.plugin);
  if (keep !== null && keep !== "") push(keep, null);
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
  return placeOfPreset(preset) === filter.place;
}

/** Each place that has a preset, with how many, in order of first appearance. */
export function placeCounts(presets: readonly PreparedPreset[]): { place: string; count: number }[] {
  const counts = new Map<string, number>();
  for (const p of presets) {
    const place = placeOfPreset(p);
    counts.set(place, (counts.get(place) ?? 0) + 1);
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
  place: string;
  prompt: string;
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
    place: preset ? placeOfPreset(preset) : place,
    prompt: preset?.prompt ?? "",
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

export type FormField = "title" | "place" | "prompt" | "agent" | "provider" | "model";
export type FormErrors = Partial<Record<FormField, string>>;

export interface CheckContext {
  /** The facts of the chosen place beyond ALWAYS_FACTS; null when unknown (not checked). */
  facts: string[] | null;
  /** The workspace's options; null when not known (the setup is not checked). */
  options: ChoiceOptions | null;
  /** The form as it was opened: a setup value kept as saved is not refused (the row is flagged instead). */
  initial: PresetForm;
}

/** The form's faults, live: an empty or long title, a malformed or unknown placeholder, a setup the workspace lacks. */
export function checkForm(form: PresetForm, ctx: CheckContext): FormErrors {
  const errors: FormErrors = {};
  const title = form.title.trim();
  if (title === "") errors.title = pst("invalid.title.empty");
  else if (Array.from(form.title).length > MAX_TITLE_CHARS) errors.title = pst("invalid.title.long", { max: MAX_TITLE_CHARS });
  if (form.place === "") errors.place = pst("invalid.place");
  const prompt = checkPrompt(form.prompt, ctx.facts);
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

function checkPrompt(prompt: string, facts: string[] | null): string | undefined {
  if (prompt.trim() === "") return pst("invalid.prompt.empty");
  const count = Array.from(prompt).length;
  if (count > MAX_PROMPT_CHARS) return pst("invalid.prompt.long", { max: MAX_PROMPT_CHARS, count });
  const names = placeholdersOf(prompt);
  if (names === null) return pst("invalid.prompt.brace");
  if (facts === null) return undefined;
  const unknown = names.filter((n) => !ALWAYS_FACTS.includes(n) && !facts.includes(n));
  return unknown.length === 0 ? undefined : pst("invalid.prompt.unknown", { names: unknown.map((n) => `{${n}}`).join(", ") });
}

/** Facts to preview the template with: the workspace and the source as they are, any other as `‹name›`. */
export function sampleFacts(prompt: string, workspace: string, plugin: string): Record<string, string> {
  // A Map, then own properties: `{constructor}` is not "in" it, and `{__proto__}` becomes a fact, not the prototype.
  const facts = new Map<string, string>([["workspace", workspace], ["plugin", plugin]]);
  for (const name of placeholdersOf(prompt) ?? []) if (!facts.has(name)) facts.set(name, `‹${name}›`);
  return Object.fromEntries(facts);
}

/* ---------- What `prepared.set` gets ---------- */

/** The person's whole state of a preset as a change: what an own preset is, what a plugin's is narrowed from. */
function changeOf(preset: PreparedPreset): PresetChange {
  const change: PresetChange = { title: preset.title, prompt: preset.prompt, hidden: preset.hidden };
  if (preset.icon !== undefined) change.icon = preset.icon;
  if (preset.choice !== undefined) change.choice = preset.choice;
  if (preset.order !== undefined) change.order = preset.order;
  if (preset.plugin === OWN) change.place = preset.place;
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
  const change: PresetChange = { ...base, title: form.title.trim(), prompt: form.prompt };
  if (form.icon === "wand") delete change.icon;
  else change.icon = form.icon;
  if (Object.keys(choice).length > 0 || preset?.choice !== undefined) change.choice = choice;
  else delete change.choice;
  if (preset === null || preset.plugin === OWN) change.place = form.place;
  if (change.hidden === false) delete change.hidden;
  return preset === null ? { preset: change } : { id: preset.id, preset: change };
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
