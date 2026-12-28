// A plugin's settings page, without the DOM (wiki: Plugin manifest, "The form"): how each setting
// of the manifest's schema is drawn, its value as the form edits it (a draft) and back, and the
// entry a picked path adds to a glob list. The page (ui/settings/PluginSettings.tsx) draws them;
// `plugin.settings`, `.set`, `.reset` and `.approve` read and write them, and the core validates.

import type { FsKind } from "@bindings/FsKind";
import type { SettingSchema } from "@bindings/SettingSchema";
import { relativeTo } from "../ui/lib/fileBrowse";
import { compareText } from "./compare";

/** How a setting is drawn. */
export type FieldKind =
  | "switch"
  | "number"
  | "select"
  | "text"
  | "path"
  | "glob-list"
  | "path-list"
  | "text-list"
  | "choice-list"
  | "secret"
  | "unsupported";

const hasChoices = (schema: SettingSchema | undefined): boolean => (schema?.enum?.length ?? 0) > 0 || (schema?.oneOf?.length ?? 0) > 0;

/** The control a schema is drawn as (the table of Plugin manifest, "The form"). */
export function fieldKindOf(schema: SettingSchema): FieldKind {
  if (schema.type === "secret") return "secret";
  if (hasChoices(schema)) return schema.type === "array" ? "unsupported" : "select";
  switch (schema.type) {
    case "boolean": return "switch";
    case "integer":
    case "number": return "number";
    case "string": return schema.format === "path" ? "path" : "text";
    case "array":
      // A list of choices: a tick per choice.
      if (hasChoices(schema.items) && schema.items?.type !== "array") return "choice-list";
      if (schema.items?.type !== "string" || hasChoices(schema.items)) return "unsupported";
      return LIST_KIND.get(schema.format) ?? "text-list";
  }
}

/**
 * The order of a page's rows: `order` as the answer gives it (the manifest's), keeping only the
 * schema's keys, each once, then any key it left out in the schema's own order. An older answer
 * has no `order`: the schema's order alone.
 */
export function rowOrder(order: readonly string[] | undefined, schema: Readonly<Record<string, unknown>>): string[] {
  const keys = Object.keys(schema);
  const seen = new Set<string>();
  const out: string[] = [];
  for (const key of [...(order ?? []), ...keys]) {
    if (seen.has(key) || !Object.hasOwn(schema, key)) continue;
    seen.add(key);
    out.push(key);
  }
  return out;
}

/** A choice list's ticks: each choice, ticked or not, then each value the file holds that is no choice (kept, ticked). */
export interface ChoiceTick {
  value: string;
  label: string;
  ticked: boolean;
  /** A value of the file that none of the choices is. */
  stray: boolean;
}

export function choiceTicks(schema: SettingSchema, draft: readonly string[]): ChoiceTick[] {
  const options = schema.items ? optionsOf(schema.items) : [];
  const known = new Set(options.map((o) => o.value));
  const ticks: ChoiceTick[] = options.map((o) => ({ ...o, ticked: draft.includes(o.value), stray: false }));
  for (const v of draft) if (!known.has(v)) ticks.push({ value: v, label: v, ticked: true, stray: true });
  return ticks;
}

/** A choice list's draft once `value` is ticked or not: in the schema's order of choices, the strays after. */
export function toggledChoice(schema: SettingSchema, draft: readonly string[], value: string, ticked: boolean): string[] {
  const next = choiceTicks(schema, draft).map((t) => (t.value === value ? { ...t, ticked } : t));
  return next.filter((t) => t.ticked).map((t) => t.value);
}

/** A select's option: the value as JSON (a select's values are text), and its label. */
export interface SettingOption {
  value: string;
  label: string;
}

/** The choices of an `enum` or a `oneOf`, each value written as JSON. */
export function optionsOf(schema: SettingSchema): SettingOption[] {
  if (schema.oneOf && schema.oneOf.length > 0) return schema.oneOf.map((c) => ({ value: JSON.stringify(c.const), label: c.title }));
  return (schema.enum ?? []).map((v) => ({ value: JSON.stringify(v), label: typeof v === "string" ? v : JSON.stringify(v) }));
}

/** What the form holds while a setting is edited: text, a switch's state, or a list of text. */
export type Draft = string | boolean | string[];

/** A value as the form shows it for `kind`; absent values are empty. */
export function draftOf(kind: FieldKind, value: unknown): Draft {
  switch (kind) {
    case "switch": return value === true;
    case "number": return typeof value === "number" ? String(value) : "";
    case "select": return value === undefined ? "" : JSON.stringify(value);
    case "glob-list":
    case "path-list":
    case "text-list": return Array.isArray(value) ? value.filter((v): v is string => typeof v === "string") : [];
    // Each value as JSON, as a select's are: a value no choice is stays, to be shown.
    case "choice-list": return Array.isArray(value) ? value.map((v) => JSON.stringify(v ?? null)) : [];
    default: return typeof value === "string" ? value : "";
  }
}

/** The words of the form's own checks, before the core's. */
export const FORM_CHECKS = {
  number: "Type a number.",
  integer: "Type a whole number.",
  choose: "Choose one of the options.",
} as const;

export type Parsed = { ok: true; value: unknown } | { ok: false; error: string };

function parseNumberDraft(text: string, schema: SettingSchema): Parsed {
  const n = text === "" ? Number.NaN : Number(text);
  if (!Number.isFinite(n)) return { ok: false, error: FORM_CHECKS.number };
  if (schema.type === "integer" && !Number.isInteger(n)) return { ok: false, error: FORM_CHECKS.integer };
  return { ok: true, value: n };
}

/** The ticked values, in the schema's order of choices, the file's strays after. */
function parseChoices(schema: SettingSchema, draft: readonly string[]): Parsed {
  const values: unknown[] = [];
  for (const t of choiceTicks(schema, draft)) {
    if (!t.ticked) continue;
    const parsed = parseSelectDraft(t.value);
    if (!parsed.ok) return parsed;
    values.push(parsed.value);
  }
  return { ok: true, value: values };
}

function parseSelectDraft(text: string): Parsed {
  try {
    return { ok: true, value: JSON.parse(text) as unknown };
  } catch {
    return { ok: false, error: FORM_CHECKS.choose };
  }
}

/**
 * A draft as the value to save. Only what the form can tell is caught here (text that is no
 * number); the schema's rules (`minimum`, `pattern`, a path's form) are the core's, whose refusal
 * is shown on the field.
 */
export function parseDraft(kind: FieldKind, schema: SettingSchema, draft: Draft): Parsed {
  switch (kind) {
    case "switch": return { ok: true, value: draft === true };
    case "number": return parseNumberDraft(typeof draft === "string" ? draft.trim() : "", schema);
    case "select": return parseSelectDraft(typeof draft === "string" ? draft : "");
    case "glob-list":
    case "path-list":
    case "text-list": return { ok: true, value: (Array.isArray(draft) ? draft : []).map((s) => s.trim()).filter((s) => s !== "") };
    case "choice-list": return parseChoices(schema, Array.isArray(draft) ? draft : []);
    default: return { ok: true, value: typeof draft === "string" ? draft : "" };
  }
}

/** The list control for a string array, by its `format`. */
const LIST_KIND = new Map<string | undefined, "glob-list" | "path-list">([["glob", "glob-list"], ["path", "path-list"]]);

/** JSON with object keys sorted, so two equal values compare equal. */
function canonical(value: unknown): string {
  if (Array.isArray(value)) return `[${value.map(canonical).join(",")}]`;
  if (value !== null && typeof value === "object") {
    const record = value as Record<string, unknown>;
    const pairs = Object.keys(record).sort(compareText).map((k) => JSON.stringify(k) + ":" + canonical(record[k]));
    return "{" + pairs.join(",") + "}";
  }
  return value === undefined ? "null" : JSON.stringify(value);
}

/** Whether two setting values are the same. */
export function sameValue(a: unknown, b: unknown): boolean {
  return canonical(a) === canonical(b);
}

/** Why a picked path cannot go in a glob list or a `path` setting (wiki: File selector). */
export const OUTSIDE_WORKSPACE = "Pick something inside the workspace folder.";

/**
 * A pick as a glob list's entry: relative to the workspace folder, `/`-separated, a folder ending
 * in `/` (`target/`), a file not (`Cargo.lock`); null outside the folder, or the folder itself.
 * A name with glob characters is added as it is: a literal path, not a pattern.
 */
export function globEntryOf(workspaceFolder: string, path: string, kind: FsKind | null): string | null {
  const rel = relativeTo(workspaceFolder, path);
  if (rel === null || rel === "") return null;
  return kind === "folder" ? `${rel}/` : rel;
}

/** A pick as a `path` setting's value: relative to the workspace folder; null outside it. */
export function pathValueOf(workspaceFolder: string, path: string): string | null {
  const rel = relativeTo(workspaceFolder, path);
  return rel === null || rel === "" ? null : rel;
}

/** `entry` added at the end of `list`, unless it is there already: then `list` and its index. */
export function withEntry(list: readonly string[], entry: string): { list: string[]; at: number; added: boolean } {
  const at = list.indexOf(entry);
  if (at >= 0) return { list: [...list], at, added: false };
  return { list: [...list, entry], at: list.length, added: true };
}
