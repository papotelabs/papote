// Settings › Prepared conversations, kept as the person left it (state/kept.ts): which editor is
// open (`?preset=<id>`, or `new`; brought back by keptPlace.ts when the page opens again), the
// editor's unsaved form, a draft tied to the preset it edits, and the list's filter. The form holds
// no secret: a template names env variables, it never holds their values.

import { isRecord } from "../../api/patch";
import { keptStore } from "../../state/kept";
import type { PresetForm } from "../../state/preparedForm";
import { INPUT_KINDS, type InputForm } from "../../state/preparedInputs";
import type { PresetFilter } from "../../state/preparedSettings";

/** The address parameter naming the open editor. */
export const PRESET_PARAM = "preset";
/** `?preset=new`: the editor of a new preset of the person's own. */
export const NEW_PRESET = "new";

/** The longest text a kept form holds in one field: past it, the draft is not read back. */
const MAX_TEXT = 20_000;
const MAX_ITEMS = 200;

const text = (v: unknown): v is string => typeof v === "string" && v.length <= MAX_TEXT;

function readInput(v: unknown, at: number): InputForm | undefined {
  if (!isRecord(v)) return undefined;
  const type = INPUT_KINDS.find((k) => k === v.type);
  const { name, label, choices, defaultText, defaultFlag, required } = v;
  if (type === undefined || !text(name) || !text(label) || !text(choices) || !text(defaultText)) return undefined;
  if (typeof defaultFlag !== "boolean" || typeof required !== "boolean") return undefined;
  // A key of its own: those of the last session could meet the new inputs' (preparedInputs.ts `newInput`).
  return { key: `kept-${at}`, name, label, type, choices, defaultText, defaultFlag, required };
}

/** Reads a kept editor form; undefined for anything else. */
export function readPresetForm(v: unknown): PresetForm | undefined {
  if (!isRecord(v)) return undefined;
  const { title, icon, places, prompt, agent, provider, model, effort, inputs } = v;
  if (!text(title) || !text(icon) || !text(prompt) || !text(agent) || !text(provider) || !text(model) || !text(effort)) return undefined;
  if (!Array.isArray(places) || places.length > MAX_ITEMS || !places.every(text)) return undefined;
  if (!Array.isArray(inputs) || inputs.length > MAX_ITEMS) return undefined;
  const read = inputs.map(readInput);
  if (read.some((i) => i === undefined)) return undefined;
  return { title, icon, places: places.filter(text), prompt, agent, provider, model, effort, inputs: read.filter((i) => i !== undefined) };
}

/** Reads a kept list filter; undefined for anything else. */
export function readPresetFilter(v: unknown): PresetFilter | undefined {
  if (!isRecord(v)) return undefined;
  if (v.kind === "all" || v.kind === "hidden") return { kind: v.kind };
  return v.kind === "place" && typeof v.place === "string" && v.place.length <= 200 ? { kind: "place", place: v.place } : undefined;
}

/** The open editor per workspace, as `?preset` last was on the page: its id, `new`, or "". */
export const presetShown = keptStore("settings.prepared.shown", "", (v) => (typeof v === "string" && v.length <= 300 ? v : undefined), { scope: "workspace" });
/** An editor's unsaved form, by `<workspace>/<preset id or new>`; null: none. */
export const presetDrafts = keptStore<PresetForm | null>("settings.prepared.draft", null, readPresetForm, { scope: "workspace", max: 50, draft: true });
/** The list's filter per workspace. */
export const presetFilter = keptStore<PresetFilter>("settings.prepared.filter", { kind: "all" }, readPresetFilter, { scope: "workspace" });

/** The draft id of the editor of `preset` (null: a new one) in `workspace`. */
export const draftIdOf = (workspace: string, preset: string | null): string => `${workspace}/${preset ?? NEW_PRESET}`;
