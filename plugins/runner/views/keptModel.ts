// What the Runner tab reads back of what it kept (kept.ts), checked as untrusted: a value of any
// other shape is undefined, and the default is used. Pure, so it is tested without a shell.

import type { LogTimestamps } from "@papote/plugin/view";
import type { Draft } from "./form.ts";

/**
 * The form open: the script it edits (null: a new one) and what it holds, the environment's names
 * only. A value typed there may be a token, and the kept store is on disk: it is never kept.
 */
export interface KeptForm {
  editing: string | null;
  name: string;
  line: string;
  cwd: string;
  worktree: boolean;
  /** The environment pairs' names, in order; their values are never kept. */
  envNames: string[];
}

/** The Runner's choice for every log it draws: wrap, and the time column. */
export interface LogOptions {
  wrap: boolean;
  timestamps: LogTimestamps;
}

/** The longest text a field of a kept form holds; a value past it is not kept. */
const MAX_TEXT = 4000;
/** The most environment pairs, and selected scripts, kept. */
const MAX_ITEMS = 200;

const text = (v: unknown): v is string => typeof v === "string" && v.length <= MAX_TEXT;
const record = (v: unknown): Record<string, unknown> | null => (typeof v === "object" && v !== null && !Array.isArray(v) ? (v as Record<string, unknown>) : null);

/** What the form holds, as kept: the environment's names, never its values. */
export function keptFormOf(editing: string | null, d: Draft): KeptForm {
  return { editing, name: d.name, line: d.line, cwd: d.cwd, worktree: d.worktree, envNames: d.env.map(([n]) => n) };
}

/**
 * The form's start from what was kept: each value taken again by name from `saved` (the edited
 * script's pairs as saved; none for a new script), empty for a name it does not have.
 */
export function draftFromKept(k: KeptForm, saved: readonly (readonly [string, string])[]): Draft {
  const env = k.envNames.map((n): [string, string] => [n, saved.find(([s]) => s === n)?.[1] ?? ""]);
  return { name: k.name, line: k.line, cwd: k.cwd, worktree: k.worktree, env };
}

/** A kept form, checked: undefined for anything else (an older shape holding values included). */
export function readForm(value: unknown): KeptForm | undefined {
  const o = record(value);
  if (!o || !(o.editing === null || text(o.editing)) || !text(o.name) || !text(o.line) || !text(o.cwd) || typeof o.worktree !== "boolean") return undefined;
  if (!Array.isArray(o.envNames) || o.envNames.length > MAX_ITEMS || !o.envNames.every(text)) return undefined;
  return { editing: o.editing, name: o.name, line: o.line, cwd: o.cwd, worktree: o.worktree, envNames: [...o.envNames] };
}

/** Rows selected in the list (their keys), checked: undefined for anything else. */
export function readRows(value: unknown): string[] | undefined {
  if (!Array.isArray(value) || value.length > MAX_ITEMS || !value.every(text)) return undefined;
  return [...new Set(value)];
}

/** The logs' options, checked: undefined for anything else. */
export function readLogOptions(value: unknown): LogOptions | undefined {
  const o = record(value);
  if (!o || typeof o.wrap !== "boolean" || (o.timestamps !== "off" && o.timestamps !== "time" && o.timestamps !== "elapsed")) return undefined;
  return { wrap: o.wrap, timestamps: o.timestamps };
}
