// The person's custom profiles as the editor handles them (wiki: Terminal plugin, Profiles; build
// step 19b): read from the backend's `custom_profiles`, turned into the editor's fields and back,
// and checked with the core's limits (`terminal.create`'s `custom`) so the person sees what is
// wrong before saving. Pure: no view, no calls. The backend checks them again, and the core too.

import type { KvEntry } from "@papote/plugin/view";

/** A custom profile, whole, as `custom_profiles` gives it. */
export interface CustomProfile {
  /** `custom:…`; empty for one not saved yet. */
  id: string;
  name: string;
  program: string;
  args: string[];
  /** The folder a session starts in; `null`: the workspace's. */
  cwd: string | null;
  env: Record<string, string>;
  /** A Lucide name. */
  icon: string;
}

/** The editor's fields, as typed. */
export interface Draft {
  name: string;
  program: string;
  /** The arguments on one line, split at spaces; a quoted part ("C:\My folder") is one. */
  args: string;
  cwd: string;
  /** The rows of the environment editor, as typed: an empty row is skipped when saved. */
  env: KvEntry[];
  icon: string;
}

/** A field the editor can name in its error line. */
export type Field = keyof Draft;

/** The core's limits (`papote-plugin-host`, `requests_terminal_custom.rs`). */
export const LIMITS = { name: 60, args: 64, argBytes: 4 * 1024, env: 64, valueBytes: 32 * 1024, icon: 40, path: 4096 } as const;

import { isObject } from "@papote/plugin/view";
const bytes = (s: string) => new TextEncoder().encode(s).length;

/** The profiles of a `custom_profiles`, `save_profile` or `remove_profile` answer; `null` when it is not one. */
export function customProfilesOf(answer: unknown): CustomProfile[] | null {
  if (!isObject(answer) || !Array.isArray(answer.profiles)) return null;
  const out: CustomProfile[] = [];
  for (const p of answer.profiles) {
    const profile = customProfileOf(p);
    if (profile) out.push(profile);
  }
  return out;
}

/** One row of `custom_profiles`; `null` when it is not a custom profile. */
function customProfileOf(p: unknown): CustomProfile | null {
  if (!isObject(p) || typeof p.id !== "string" || !p.id.startsWith("custom:") || typeof p.name !== "string" || typeof p.program !== "string") return null;
  return {
    id: p.id,
    name: p.name,
    program: p.program,
    args: Array.isArray(p.args) ? p.args.filter((a): a is string => typeof a === "string") : [],
    cwd: typeof p.cwd === "string" && p.cwd !== "" ? p.cwd : null,
    env: stringEntries(p.env),
    icon: typeof p.icon === "string" && p.icon !== "" ? p.icon : "terminal",
  };
}

/** The string values of an object, as a record; empty for anything else. */
function stringEntries(value: unknown): Record<string, string> {
  const env: Record<string, string> = {};
  if (!isObject(value)) return env;
  for (const [k, v] of Object.entries(value)) if (typeof v === "string") env[k] = v;
  return env;
}

/** The arguments of one line: split at spaces and tabs; double quotes keep spaces in, and are dropped. */
export function splitArgs(line: string): string[] {
  const out: string[] = [];
  let current = "", quoted = false, started = false;
  for (const ch of line) {
    if (ch === "\"") {
      quoted = !quoted;
      started = true;
    } else if (!quoted && (ch === " " || ch === "\t")) {
      if (started) out.push(current);
      current = "";
      started = false;
    } else {
      current += ch;
      started = true;
    }
  }
  if (started) out.push(current);
  return out;
}

/** The line {@link splitArgs} reads back as `args`: an argument with a space, or empty, is quoted. */
export function joinArgs(args: readonly string[]): string {
  return args.map((a) => (a === "" || /[ \t]/.test(a) ? `"${a}"` : a)).join(" ");
}

/** The editor's fields for `profile`, or empty ones for a new profile. */
export function draftOf(profile: CustomProfile | null): Draft {
  if (!profile) return { name: "", program: "", args: "", cwd: "", env: [], icon: "terminal" };
  return {
    name: profile.name,
    program: profile.program,
    args: joinArgs(profile.args),
    cwd: profile.cwd ?? "",
    env: Object.entries(profile.env).map(([name, value]) => ({ name, value })),
    icon: profile.icon,
  };
}

/** What is wrong, as a key of the view's words and its values. */
export interface Problem {
  field: Field;
  key: "bad.name" | "bad.program" | "bad.args" | "bad.arg" | "bad.cwd" | "bad.envLine" | "bad.envName" | "bad.envPapote" | "bad.envTwice" | "bad.envCount" | "bad.envValue" | "bad.icon" | "bad.nul";
  vars?: Record<string, string | number>;
}

/** What `save_profile` takes from `draft`, or the first thing wrong, in the editor's order. */
export function profileOf(draft: Draft, id: string): { profile: Omit<CustomProfile, "id"> & { id?: string } } | { problem: Problem } {
  const fail = (field: Field, key: Problem["key"], vars?: Problem["vars"]) => ({ problem: vars ? { field, key, vars } : { field, key } });
  const nul = nulProblem(draft);
  if (nul) return { problem: nul };
  const name = draft.name.trim();
  if (name === "" || Array.from(name).length > LIMITS.name) return fail("name", "bad.name", { max: LIMITS.name });
  const program = draft.program.trim();
  if (program === "" || bytes(program) > LIMITS.path) return fail("program", "bad.program");
  const args = splitArgs(draft.args);
  if (args.length > LIMITS.args) return fail("args", "bad.args", { max: LIMITS.args });
  const long = args.findIndex((a) => bytes(a) > LIMITS.argBytes);
  if (long >= 0) return fail("args", "bad.arg", { n: long + 1, max: LIMITS.argBytes / 1024 });
  const cwd = draft.cwd.trim();
  if (bytes(cwd) > LIMITS.path) return fail("cwd", "bad.cwd");
  const read = readEnv(draft.env);
  if ("problem" in read) return read;
  const env = read.env;
  if (Object.keys(env).length > LIMITS.env) return fail("env", "bad.envCount", { max: LIMITS.env });
  if (draft.icon.length > LIMITS.icon || !/^[a-z0-9-]+$/.test(draft.icon)) return fail("icon", "bad.icon");
  const profile = { name, program, args, cwd: cwd === "" ? null : cwd, env, icon: draft.icon };
  return { profile: id === "" ? profile : { id, ...profile } };
}

/** The problem of each wrong field, in the editor's order: every field is checked alone, so one error hides no other. */
export function problemsOf(draft: Draft): Problem[] {
  const valid: Draft = { name: "n", program: "p", args: "", cwd: "", env: [], icon: "terminal" };
  const alone = (field: Field): Problem[] => {
    const checked = profileOf({ ...valid, [field]: draft[field] }, "");
    return "problem" in checked ? [checked.problem] : [];
  };
  return (["name", "program", "args", "cwd", "env", "icon"] as const).flatMap(alone);
}

/** The first field holding a NUL character, in the editor's order. */
function nulProblem(draft: Draft): Problem | null {
  const field = (["name", "program", "args", "cwd"] as const).find((f) => draft[f].includes("\0"));
  if (field) return { field, key: "bad.nul" };
  const envHasNul = draft.env.some((e) => e.name.includes("\0") || e.value.includes("\0"));
  return envHasNul ? { field: "env", key: "bad.nul" } : null;
}

/** The environment rows as a record, or the first row that is wrong. */
function readEnv(rows: Draft["env"]): { env: Record<string, string> } | { problem: Problem } {
  const env: Record<string, string> = {};
  for (const [i, row] of rows.entries()) {
    const key = row.name.trim();
    // A row with neither a name nor a value is the editor's blank one: skipped.
    if (key === "" && row.value === "") continue;
    const bad = envRowProblem(key, row.value, i + 1, env);
    if (bad) return { problem: bad };
    env[key] = row.value;
  }
  return { env };
}

/** What is wrong with the environment row `n` (`key`, `value`), given the rows kept before it. */
function envRowProblem(key: string, value: string, n: number, kept: Record<string, string>): Problem | null {
  const fail = (k: Problem["key"], vars: Problem["vars"]): Problem => ({ field: "env", key: k, vars });
  if (key === "") return fail("bad.envLine", { n });
  if (!/^[A-Za-z_]\w*$/.test(key)) return fail("bad.envName", { n, name: key });
  if (key.toUpperCase().startsWith("PAPOTE_")) return fail("bad.envPapote", { n, name: key });
  if (Object.hasOwn(kept, key)) return fail("bad.envTwice", { n, name: key });
  if (bytes(value) > LIMITS.valueBytes) return fail("bad.envValue", { n, max: LIMITS.valueBytes / 1024 });
  return null;
}

/**
 * The editor's fields as the view keeps them across a tab switch, a reload or a restart: as typed,
 * but the environment rows by their names alone. A value may be a secret: it is never kept.
 */
export interface KeptDraft {
  name: string;
  program: string;
  args: string;
  cwd: string;
  envNames: string[];
  icon: string;
}

/** The profiles dialog as kept: its list open, or the editor of profile `id` (`""`: a new one) with what was typed. */
export type KeptDialog = { view: "list" } | { view: "editor"; id: string; draft: KeptDraft };

/** The longest text kept in a field (the JSON stays within the store's 16 KiB). */
const KEPT_TEXT = 2048;
const keptText = (v: unknown, max = KEPT_TEXT): v is string => typeof v === "string" && v.length <= max;

/** What `draft` keeps: its fields, and its environment rows' names, never their values. */
export function keptDraftOf(draft: Draft): KeptDraft {
  const cut = (s: string) => s.slice(0, KEPT_TEXT);
  return {
    name: cut(draft.name), program: cut(draft.program), args: cut(draft.args), cwd: cut(draft.cwd),
    envNames: draft.env.map((e) => e.name.slice(0, 256)).slice(0, LIMITS.env), icon: draft.icon.slice(0, LIMITS.icon),
  };
}

/** The editor's fields from what was kept: a row's value is the saved profile's for that name, else empty (the person types it again). */
export function draftFromKept(kept: KeptDraft, profile: CustomProfile | null): Draft {
  const env = kept.envNames.map((name) => ({ name, value: profile !== null && Object.hasOwn(profile.env, name) ? (profile.env[name] ?? "") : "" }));
  return { name: kept.name, program: kept.program, args: kept.args, cwd: kept.cwd, env, icon: kept.icon };
}

/** The dialog as kept, checked; undefined for anything else. */
export function readKeptDialog(v: unknown): KeptDialog | undefined {
  if (!isObject(v)) return undefined;
  if (v.view === "list") return { view: "list" };
  const d = v.draft;
  if (v.view !== "editor" || !keptText(v.id, 200) || (v.id !== "" && !v.id.startsWith("custom:")) || !isObject(d)) return undefined;
  if (!keptText(d.name) || !keptText(d.program) || !keptText(d.args) || !keptText(d.cwd) || !keptText(d.icon, LIMITS.icon)) return undefined;
  if (!Array.isArray(d.envNames) || d.envNames.length > LIMITS.env || !d.envNames.every((n) => keptText(n, 256))) return undefined;
  return { view: "editor", id: v.id, draft: { name: d.name, program: d.program, args: d.args, cwd: d.cwd, envNames: d.envNames as string[], icon: d.icon } };
}

/** A profile's line in the list: its program and arguments. */
export function commandLine(profile: CustomProfile): string {
  return [profile.program, joinArgs(profile.args)].filter((s) => s !== "").join(" ");
}
